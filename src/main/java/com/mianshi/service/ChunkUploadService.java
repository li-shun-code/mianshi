package com.mianshi.service;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.config.AppProperties;
import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.entity.KnowledgeFolder;
import com.mianshi.entity.UploadTask;
import com.mianshi.mapper.KnowledgeDocMapper;
import com.mianshi.mapper.UploadTaskMapper;
import com.mianshi.rag.DocumentParser;
import com.mianshi.rag.SafeArchiveExtractor;
import com.mianshi.rag.VectorlessRagService;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;
import org.springframework.web.multipart.MultipartFile;

import java.nio.channels.FileChannel;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

@Slf4j
@Service
@RequiredArgsConstructor
public class ChunkUploadService {

    private final AppProperties appProperties;
    private final UploadTaskMapper uploadTaskMapper;
    private final KnowledgeDocMapper docMapper;
    private final KnowledgeFolderService folderService;
    private final SafeArchiveExtractor archiveExtractor;
    private final DocumentParser documentParser;
    private final VectorlessRagService ragService;

    private final ConcurrentHashMap<String, Object> fileLocks = new ConcurrentHashMap<>();

    public record CheckResult(
            boolean instantUpload,
            Long taskId,
            String status,
            List<Integer> uploadedChunks
    ) {}

    public CheckResult checkUpload(
            String fileHash,
            String fileName,
            long fileSize,
            int chunkSize,
            int totalChunks,
            Long targetFolderId
    ) {
        long folderId = targetFolderId == null ? 0L : targetFolderId;
        Object lock = fileLocks.computeIfAbsent(fileHash, k -> new Object());
        synchronized (lock) {
            // 1. Check if identical non-archive document already indexed in same folder (instant upload)
            if (!archiveExtractor.isArchive(fileName)) {
                KnowledgeDoc existingDoc = docMapper.selectOne(new LambdaQueryWrapper<KnowledgeDoc>()
                        .eq(KnowledgeDoc::getFileHash, fileHash)
                        .eq(KnowledgeDoc::getFolderId, folderId)
                        .eq(KnowledgeDoc::getStatus, "READY")
                        .last("LIMIT 1"));
                if (existingDoc != null) {
                    return new CheckResult(true, null, "READY", List.of());
                }
            }

            UploadTask task = uploadTaskMapper.selectOne(new LambdaQueryWrapper<UploadTask>()
                    .eq(UploadTask::getFileHash, fileHash)
                    .last("LIMIT 1"));

            if (task == null) {
                task = UploadTask.builder()
                        .fileHash(fileHash)
                        .fileName(fileName)
                        .fileSize(fileSize)
                        .chunkSize(chunkSize)
                        .totalChunks(totalChunks)
                        .uploadedChunks(new ArrayList<>())
                        .targetFolderId(folderId)
                        .status("UPLOADING")
                        .build();
                uploadTaskMapper.insert(task);
            } else if ("READY".equals(task.getStatus()) || "FAILED".equals(task.getStatus())) {
                // Allow re-upload if previous task failed or archive re-import requested
                task.setFileName(fileName);
                task.setFileSize(fileSize);
                task.setChunkSize(chunkSize);
                task.setTotalChunks(totalChunks);
                task.setTargetFolderId(folderId);
                task.setUploadedChunks(new ArrayList<>());
                task.setStatus("UPLOADING");
                task.setErrorMsg(null);
                uploadTaskMapper.updateById(task);
            }

            // Reconcile recorded chunks with actual files on disk
            Path tmpDir = getTempChunkDir(fileHash);
            List<Integer> verifiedChunks = new ArrayList<>();
            if (Files.isDirectory(tmpDir)) {
                for (int i = 0; i < totalChunks; i++) {
                    if (Files.exists(tmpDir.resolve(i + ".part"))) {
                        verifiedChunks.add(i);
                    }
                }
            }
            task.setUploadedChunks(verifiedChunks);
            uploadTaskMapper.updateById(task);

            return new CheckResult(false, task.getId(), task.getStatus(), verifiedChunks);
        }
    }

    public List<Integer> saveChunk(String fileHash, int chunkIndex, MultipartFile file) {
        Object lock = fileLocks.computeIfAbsent(fileHash, k -> new Object());
        synchronized (lock) {
            UploadTask task = uploadTaskMapper.selectOne(new LambdaQueryWrapper<UploadTask>()
                    .eq(UploadTask::getFileHash, fileHash)
                    .last("LIMIT 1"));
            if (task == null) {
                throw new IllegalArgumentException("上传任务不存在，请先调用 check 接口");
            }
            try {
                Path tmpDir = getTempChunkDir(fileHash);
                Files.createDirectories(tmpDir);
                Path partFile = tmpDir.resolve(chunkIndex + ".part");
                file.transferTo(partFile);

                Set<Integer> chunkSet = new TreeSet<>(task.getUploadedChunks() == null ? List.of() : task.getUploadedChunks());
                chunkSet.add(chunkIndex);
                List<Integer> updated = new ArrayList<>(chunkSet);
                task.setUploadedChunks(updated);
                uploadTaskMapper.updateById(task);
                return updated;
            } catch (Exception e) {
                throw new IllegalStateException("写入分片失败: " + e.getMessage(), e);
            }
        }
    }

    public UploadTask mergeAndProcess(String fileHash) {
        Object lock = fileLocks.computeIfAbsent(fileHash, k -> new Object());
        UploadTask task;
        Path mergedFile;
        synchronized (lock) {
            task = uploadTaskMapper.selectOne(new LambdaQueryWrapper<UploadTask>()
                    .eq(UploadTask::getFileHash, fileHash)
                    .last("LIMIT 1"));
            if (task == null) {
                throw new IllegalArgumentException("上传任务不存在");
            }

            Path tmpDir = getTempChunkDir(fileHash);
            for (int i = 0; i < task.getTotalChunks(); i++) {
                if (!Files.exists(tmpDir.resolve(i + ".part"))) {
                    throw new IllegalStateException("缺少分片 #" + i + "，请继续断点续传");
                }
            }

            task.setStatus("MERGING");
            uploadTaskMapper.updateById(task);

            try {
                Path knowledgeRoot = Path.of(appProperties.getStorage().getDataDir(), "knowledge");
                Files.createDirectories(knowledgeRoot);
                String safeName = sanitizeFileName(task.getFileName());
                String uniqueDir = fileHash.substring(0, Math.min(12, fileHash.length())) + "_" + System.currentTimeMillis();
                Path targetDir = knowledgeRoot.resolve(uniqueDir);
                Files.createDirectories(targetDir);
                mergedFile = targetDir.resolve(safeName);

                try (FileChannel outChannel = FileChannel.open(mergedFile,
                        StandardOpenOption.CREATE, StandardOpenOption.WRITE, StandardOpenOption.TRUNCATE_EXISTING)) {
                    for (int i = 0; i < task.getTotalChunks(); i++) {
                        Path part = tmpDir.resolve(i + ".part");
                        try (FileChannel inChannel = FileChannel.open(part, StandardOpenOption.READ)) {
                            long pos = 0;
                            long size = inChannel.size();
                            while (pos < size) {
                                pos += inChannel.transferTo(pos, size - pos, outChannel);
                            }
                        }
                    }
                }
                deleteDirectoryQuietly(tmpDir);
            } catch (Exception e) {
                task.setStatus("FAILED");
                task.setErrorMsg("合并分片失败: " + e.getMessage());
                uploadTaskMapper.updateById(task);
                throw new IllegalStateException("合并分片失败: " + e.getMessage(), e);
            }
        }

        // Process extraction & indexing asynchronously on a Java 21 virtual thread
        UploadTask finalTask = task;
        Path finalMerged = mergedFile;
        Thread.startVirtualThread(() -> processMergedFile(finalTask.getId(), finalMerged));
        return task;
    }

    public UploadTask getTask(Long taskId) {
        return uploadTaskMapper.selectById(taskId);
    }

    private void processMergedFile(Long taskId, Path mergedFile) {
        UploadTask task = uploadTaskMapper.selectById(taskId);
        if (task == null) return;
        try {
            String fileName = task.getFileName();
            Long baseFolderId = task.getTargetFolderId() == null ? 0L : task.getTargetFolderId();

            if (archiveExtractor.isArchive(fileName)) {
                task.setStatus("EXTRACTING");
                uploadTaskMapper.updateById(task);

                Path extractDir = mergedFile.getParent().resolve("extracted");
                List<SafeArchiveExtractor.ExtractedFile> extractedFiles = archiveExtractor.extract(mergedFile, extractDir);
                Files.deleteIfExists(mergedFile);

                task.setStatus("INDEXING");
                uploadTaskMapper.updateById(task);

                // Create top-level folder named after the archive if entries don't already share a single root folder
                Long archiveRootFolderId = baseFolderId;
                if (!sharesSingleTopFolder(extractedFiles)) {
                    KnowledgeFolder rootFolder = folderService.createFolder(baseFolderId, stripArchiveExt(fileName), fileName);
                    archiveRootFolderId = rootFolder.getId();
                }

                int indexedCount = 0;
                for (SafeArchiveExtractor.ExtractedFile ef : extractedFiles) {
                    if (!documentParser.isSupportedDocument(ef.relativePath())) {
                        continue;
                    }
                    String rel = ef.relativePath();
                    int lastSlash = rel.lastIndexOf('/');
                    String parentRelDir = lastSlash > 0 ? rel.substring(0, lastSlash) : "";
                    KnowledgeFolder targetFolder = folderService.ensureFolderPath(archiveRootFolderId, parentRelDir, fileName);
                    Long docFolderId = targetFolder != null ? targetFolder.getId() : archiveRootFolderId;
                    String displayRelPath = targetFolder != null
                            ? (targetFolder.getFullPath().replaceFirst("^/", "") + "/" + ef.absolutePath().getFileName())
                            : rel;
                    ragService.indexDocument(ef.absolutePath(), docFolderId, displayRelPath, null);
                    indexedCount++;
                }

                if (indexedCount == 0) {
                    throw new IllegalStateException("压缩包内未找到可解析文档（支持 .md / .txt / .pdf / .docx）");
                }
            } else {
                if (!documentParser.isSupportedDocument(fileName)) {
                    Files.deleteIfExists(mergedFile);
                    throw new IllegalArgumentException("不支持的文件类型，请上传 .md / .txt / .pdf / .docx 或压缩包");
                }
                task.setStatus("INDEXING");
                uploadTaskMapper.updateById(task);

                String relPath = fileName;
                if (baseFolderId != 0L) {
                    KnowledgeFolder f = folderService.ensureFolderPath(baseFolderId, "", null);
                    if (f != null) {
                        relPath = f.getFullPath().replaceFirst("^/", "") + "/" + fileName;
                    }
                }
                ragService.indexDocument(mergedFile, baseFolderId, relPath, task.getFileHash());
            }

            task.setStatus("READY");
            task.setErrorMsg(null);
            uploadTaskMapper.updateById(task);
        } catch (Exception e) {
            log.error("Failed to process uploaded file for task {}", taskId, e);
            task.setStatus("FAILED");
            task.setErrorMsg(e.getMessage());
            uploadTaskMapper.updateById(task);
        }
    }

    private boolean sharesSingleTopFolder(List<SafeArchiveExtractor.ExtractedFile> files) {
        if (files.isEmpty()) return false;
        String top = null;
        for (SafeArchiveExtractor.ExtractedFile f : files) {
            int slash = f.relativePath().indexOf('/');
            if (slash <= 0) return false;
            String currTop = f.relativePath().substring(0, slash);
            if (top == null) {
                top = currTop;
            } else if (!top.equals(currTop)) {
                return false;
            }
        }
        return true;
    }

    private Path getTempChunkDir(String fileHash) {
        return Path.of(appProperties.getStorage().getDataDir(), "uploads", "tmp", fileHash);
    }

    private String sanitizeFileName(String name) {
        return name.replaceAll("[\\\\/:*?\"<>|]", "_");
    }

    private String stripArchiveExt(String name) {
        String lower = name.toLowerCase(Locale.ROOT);
        if (lower.endsWith(".tar.gz")) return name.substring(0, name.length() - 7);
        int dot = name.lastIndexOf('.');
        return dot > 0 ? name.substring(0, dot) : name;
    }

    private void deleteDirectoryQuietly(Path dir) {
        if (!Files.exists(dir)) return;
        try (var walk = Files.walk(dir)) {
            walk.sorted(Comparator.reverseOrder()).forEach(p -> {
                try {
                    Files.deleteIfExists(p);
                } catch (Exception ignored) {}
            });
        } catch (Exception ignored) {}
    }
}
