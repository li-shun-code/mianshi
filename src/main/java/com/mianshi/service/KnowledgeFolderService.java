package com.mianshi.service;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.entity.KnowledgeFolder;
import com.mianshi.mapper.KnowledgeDocMapper;
import com.mianshi.mapper.KnowledgeFolderMapper;
import com.mianshi.rag.VectorlessRagService;
import lombok.Data;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

@Slf4j
@Service
@RequiredArgsConstructor
public class KnowledgeFolderService {

    private final KnowledgeFolderMapper folderMapper;
    private final KnowledgeDocMapper docMapper;
    private final VectorlessRagService ragService;

    @Data
    public static class FolderTreeNode {
        private Long id;
        private Long parentId;
        private String name;
        private String fullPath;
        private String sourceArchive;
        private int docCount;
        private List<FolderTreeNode> children = new ArrayList<>();
    }

    public List<FolderTreeNode> getFolderTree() {
        List<KnowledgeFolder> allFolders = folderMapper.selectList(
                new LambdaQueryWrapper<KnowledgeFolder>().orderByAsc(KnowledgeFolder::getId)
        );
        List<KnowledgeDoc> allDocs = docMapper.selectList(new LambdaQueryWrapper<>());

        Map<Long, Integer> directCounts = new HashMap<>();
        for (KnowledgeDoc doc : allDocs) {
            long fid = doc.getFolderId() == null ? 0L : doc.getFolderId();
            directCounts.merge(fid, 1, Integer::sum);
        }

        Map<Long, FolderTreeNode> nodeMap = new LinkedHashMap<>();
        for (KnowledgeFolder f : allFolders) {
            FolderTreeNode node = new FolderTreeNode();
            node.setId(f.getId());
            node.setParentId(f.getParentId());
            node.setName(f.getName());
            node.setFullPath(f.getFullPath());
            node.setSourceArchive(f.getSourceArchive());
            node.setDocCount(directCounts.getOrDefault(f.getId(), 0));
            nodeMap.put(f.getId(), node);
        }

        List<FolderTreeNode> roots = new ArrayList<>();
        for (FolderTreeNode node : nodeMap.values()) {
            if (node.getParentId() == null || node.getParentId() == 0L || !nodeMap.containsKey(node.getParentId())) {
                roots.add(node);
            } else {
                nodeMap.get(node.getParentId()).getChildren().add(node);
            }
        }
        return roots;
    }

    public KnowledgeFolder createFolder(Long parentId, String name, String sourceArchive) {
        long pid = parentId == null ? 0L : parentId;
        String cleanName = sanitizeFolderName(name);
        if (cleanName.isEmpty()) {
            throw new IllegalArgumentException("文件夹名称不能为空");
        }

        // Reuse existing folder if same name under same parent
        KnowledgeFolder existing = folderMapper.selectOne(new LambdaQueryWrapper<KnowledgeFolder>()
                .eq(KnowledgeFolder::getParentId, pid)
                .eq(KnowledgeFolder::getName, cleanName)
                .last("LIMIT 1"));
        if (existing != null) {
            return existing;
        }

        String parentPath = "";
        if (pid != 0L) {
            KnowledgeFolder parent = folderMapper.selectById(pid);
            if (parent == null) {
                throw new IllegalArgumentException("父目录不存在");
            }
            parentPath = parent.getFullPath();
        }
        String fullPath = parentPath + "/" + cleanName;

        KnowledgeFolder folder = KnowledgeFolder.builder()
                .parentId(pid)
                .name(cleanName)
                .fullPath(fullPath)
                .sourceArchive(sourceArchive)
                .build();
        folderMapper.insert(folder);
        return folder;
    }

    /**
     * Recursively creates/reuses multi-level folders matching a relative directory path (e.g. "Java面经/并发编程/JUC").
     */
    public KnowledgeFolder ensureFolderPath(Long baseParentId, String relativeDirPath, String sourceArchive) {
        long currentParentId = baseParentId == null ? 0L : baseParentId;
        if (relativeDirPath == null || relativeDirPath.isBlank()) {
            return currentParentId == 0L ? null : folderMapper.selectById(currentParentId);
        }
        String[] parts = relativeDirPath.replace('\\', '/').split("/");
        KnowledgeFolder current = null;
        for (String part : parts) {
            String trimmed = part.trim();
            if (trimmed.isEmpty() || ".".equals(trimmed)) {
                continue;
            }
            current = createFolder(currentParentId, trimmed, sourceArchive);
            currentParentId = current.getId();
        }
        return current;
    }

    public KnowledgeFolder renameFolder(Long folderId, String newName) {
        KnowledgeFolder folder = folderMapper.selectById(folderId);
        if (folder == null) {
            throw new IllegalArgumentException("目录不存在");
        }
        String cleanName = sanitizeFolderName(newName);
        if (cleanName.isEmpty()) {
            throw new IllegalArgumentException("文件夹名称不能为空");
        }
        String oldPath = folder.getFullPath();
        String parentPath = "";
        if (folder.getParentId() != null && folder.getParentId() != 0L) {
            KnowledgeFolder parent = folderMapper.selectById(folder.getParentId());
            if (parent != null) {
                parentPath = parent.getFullPath();
            }
        }
        String newPath = parentPath + "/" + cleanName;
        folder.setName(cleanName);
        folder.setFullPath(newPath);
        folderMapper.updateById(folder);

        // Update descendant full_path values
        List<KnowledgeFolder> descendants = folderMapper.selectList(
                new LambdaQueryWrapper<KnowledgeFolder>().likeRight(KnowledgeFolder::getFullPath, oldPath + "/")
        );
        for (KnowledgeFolder child : descendants) {
            child.setFullPath(newPath + child.getFullPath().substring(oldPath.length()));
            folderMapper.updateById(child);
        }
        return folder;
    }

    public void deleteFolderRecursive(Long folderId) {
        KnowledgeFolder folder = folderMapper.selectById(folderId);
        if (folder == null) {
            return;
        }
        List<Long> folderIds = collectDescendantFolderIds(folderId);
        List<KnowledgeDoc> docs = docMapper.selectList(
                new LambdaQueryWrapper<KnowledgeDoc>().in(KnowledgeDoc::getFolderId, folderIds)
        );
        for (KnowledgeDoc doc : docs) {
            deleteDocument(doc.getId());
        }
        folderMapper.deleteByIds(folderIds);
    }

    public void deleteDocument(Long docId) {
        KnowledgeDoc doc = docMapper.selectById(docId);
        if (doc == null) {
            return;
        }
        ragService.deleteDocumentIndex(docId);
        docMapper.deleteById(docId);
        if (doc.getStoragePath() != null && !doc.getStoragePath().isBlank()) {
            try {
                Files.deleteIfExists(Path.of(doc.getStoragePath()));
            } catch (Exception e) {
                log.warn("Failed to delete local knowledge file {}: {}", doc.getStoragePath(), e.getMessage());
            }
        }
    }

    public List<Long> listDescendantDocIds(Long folderId) {
        List<Long> folderIds = collectDescendantFolderIds(folderId);
        if (folderIds.isEmpty()) {
            return List.of();
        }
        return docMapper.selectList(new LambdaQueryWrapper<KnowledgeDoc>()
                        .in(KnowledgeDoc::getFolderId, folderIds)
                        .eq(KnowledgeDoc::getStatus, "READY"))
                .stream()
                .map(KnowledgeDoc::getId)
                .toList();
    }

    public List<Long> collectDescendantFolderIds(Long rootFolderId) {
        List<KnowledgeFolder> all = folderMapper.selectList(new LambdaQueryWrapper<>());
        Map<Long, List<Long>> childrenMap = new HashMap<>();
        for (KnowledgeFolder f : all) {
            childrenMap.computeIfAbsent(f.getParentId(), k -> new ArrayList<>()).add(f.getId());
        }
        List<Long> result = new ArrayList<>();
        Deque<Long> stack = new ArrayDeque<>();
        stack.push(rootFolderId);
        while (!stack.isEmpty()) {
            Long curr = stack.pop();
            result.add(curr);
            for (Long childId : childrenMap.getOrDefault(curr, List.of())) {
                stack.push(childId);
            }
        }
        return result;
    }

    private String sanitizeFolderName(String name) {
        if (name == null) return "";
        return name.replace('/', ' ').replace('\\', ' ').trim();
    }
}
