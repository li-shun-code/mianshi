package com.mianshi.rag;

import lombok.extern.slf4j.Slf4j;
import org.apache.commons.compress.archivers.ArchiveEntry;
import org.apache.commons.compress.archivers.sevenz.SevenZArchiveEntry;
import org.apache.commons.compress.archivers.sevenz.SevenZFile;
import org.apache.commons.compress.archivers.tar.TarArchiveInputStream;
import org.apache.commons.compress.archivers.zip.ZipArchiveEntry;
import org.apache.commons.compress.archivers.zip.ZipFile;
import org.apache.commons.compress.compressors.gzip.GzipCompressorInputStream;
import org.springframework.stereotype.Component;

import java.io.BufferedInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;
import java.util.Locale;

/**
 * Safely extracts .zip, .tar.gz/.tgz, and .7z archives while preserving original folder hierarchy,
 * defending against Zip Slip and Zip Bomb, and skipping OS metadata files.
 */
@Slf4j
@Component
public class SafeArchiveExtractor {

    private static final int MAX_FILES = 300;
    private static final long MAX_TOTAL_BYTES = 500L * 1024 * 1024; // 500 MB

    public record ExtractedFile(Path absolutePath, String relativePath) {}

    public boolean isArchive(String fileName) {
        if (fileName == null) {
            return false;
        }
        String lower = fileName.toLowerCase(Locale.ROOT);
        return lower.endsWith(".zip")
                || lower.endsWith(".tar.gz")
                || lower.endsWith(".tgz")
                || lower.endsWith(".7z");
    }

    public List<ExtractedFile> extract(Path archiveFile, Path extractRoot) {
        String lower = archiveFile.getFileName().toString().toLowerCase(Locale.ROOT);
        try {
            Files.createDirectories(extractRoot);
            if (lower.endsWith(".zip")) {
                return extractZip(archiveFile, extractRoot);
            } else if (lower.endsWith(".tar.gz") || lower.endsWith(".tgz")) {
                return extractTarGz(archiveFile, extractRoot);
            } else if (lower.endsWith(".7z")) {
                return extract7z(archiveFile, extractRoot);
            }
            throw new IllegalArgumentException("不支持的压缩包格式: " + archiveFile.getFileName());
        } catch (Exception e) {
            throw new IllegalStateException("解压压缩包失败: " + e.getMessage(), e);
        }
    }

    private List<ExtractedFile> extractZip(Path archiveFile, Path extractRoot) throws Exception {
        // Try UTF-8 first; if entries look garbled or fail, fall back to GBK
        try {
            return doExtractZip(archiveFile, extractRoot, "UTF-8");
        } catch (Exception utf8Ex) {
            log.warn("UTF-8 zip extraction failed, retrying with GBK: {}", utf8Ex.getMessage());
            return doExtractZip(archiveFile, extractRoot, "GBK");
        }
    }

    private List<ExtractedFile> doExtractZip(Path archiveFile, Path extractRoot, String encoding) throws Exception {
        List<ExtractedFile> results = new ArrayList<>();
        long[] totalBytes = {0L};
        int[] fileCount = {0};

        try (ZipFile zipFile = ZipFile.builder().setPath(archiveFile).setCharset(encoding).get()) {
            Enumeration<ZipArchiveEntry> entries = zipFile.getEntries();
            while (entries.hasMoreElements()) {
                ZipArchiveEntry entry = entries.nextElement();
                String rel = normalizeEntryName(entry.getName());
                if (rel == null || shouldIgnore(rel) || entry.isDirectory()) {
                    continue;
                }
                Path target = resolveSafeTarget(extractRoot, rel);
                Files.createDirectories(target.getParent());
                try (InputStream is = zipFile.getInputStream(entry)) {
                    copyWithLimits(is, target, fileCount, totalBytes);
                }
                results.add(new ExtractedFile(target, rel));
            }
        }
        return results;
    }

    private List<ExtractedFile> extractTarGz(Path archiveFile, Path extractRoot) throws Exception {
        List<ExtractedFile> results = new ArrayList<>();
        long[] totalBytes = {0L};
        int[] fileCount = {0};

        try (InputStream fi = Files.newInputStream(archiveFile);
             BufferedInputStream bi = new BufferedInputStream(fi);
             GzipCompressorInputStream gzi = new GzipCompressorInputStream(bi);
             TarArchiveInputStream tai = new TarArchiveInputStream(gzi, "UTF-8")) {
            ArchiveEntry entry;
            while ((entry = tai.getNextEntry()) != null) {
                String rel = normalizeEntryName(entry.getName());
                if (rel == null || shouldIgnore(rel) || entry.isDirectory()) {
                    continue;
                }
                Path target = resolveSafeTarget(extractRoot, rel);
                Files.createDirectories(target.getParent());
                copyWithLimits(tai, target, fileCount, totalBytes);
                results.add(new ExtractedFile(target, rel));
            }
        }
        return results;
    }

    private List<ExtractedFile> extract7z(Path archiveFile, Path extractRoot) throws Exception {
        List<ExtractedFile> results = new ArrayList<>();
        long[] totalBytes = {0L};
        int[] fileCount = {0};

        try (SevenZFile sevenZ = SevenZFile.builder().setPath(archiveFile).get()) {
            SevenZArchiveEntry entry;
            while ((entry = sevenZ.getNextEntry()) != null) {
                String rel = normalizeEntryName(entry.getName());
                if (rel == null || shouldIgnore(rel) || entry.isDirectory()) {
                    continue;
                }
                Path target = resolveSafeTarget(extractRoot, rel);
                Files.createDirectories(target.getParent());
                try (InputStream is = sevenZ.getInputStream(entry)) {
                    copyWithLimits(is, target, fileCount, totalBytes);
                }
                results.add(new ExtractedFile(target, rel));
            }
        }
        return results;
    }

    private void copyWithLimits(InputStream is, Path target, int[] fileCount, long[] totalBytes) throws Exception {
        if (++fileCount[0] > MAX_FILES) {
            throw new IllegalStateException("压缩包内文件数量超过上限 (" + MAX_FILES + ")");
        }
        byte[] buf = new byte[8192];
        try (OutputStream os = Files.newOutputStream(target)) {
            int read;
            while ((read = is.read(buf)) != -1) {
                totalBytes[0] += read;
                if (totalBytes[0] > MAX_TOTAL_BYTES) {
                    throw new IllegalStateException("压缩包解压总大小超过上限 (500MB)");
                }
                os.write(buf, 0, read);
            }
        }
    }

    private Path resolveSafeTarget(Path extractRoot, String normalizedRel) {
        Path normRoot = extractRoot.toAbsolutePath().normalize();
        Path target = normRoot.resolve(normalizedRel).normalize();
        if (!target.startsWith(normRoot)) {
            throw new SecurityException("检测到非法压缩包路径穿越 (Zip Slip): " + normalizedRel);
        }
        return target;
    }

    private String normalizeEntryName(String rawName) {
        if (rawName == null) {
            return null;
        }
        String unified = rawName.replace('\\', '/').trim();
        while (unified.startsWith("/")) {
            unified = unified.substring(1);
        }
        if (unified.isEmpty() || unified.contains("..")) {
            if (unified.contains("..")) {
                throw new SecurityException("压缩包包含非法相对路径: " + rawName);
            }
            return null;
        }
        return unified;
    }

    private boolean shouldIgnore(String relPath) {
        String[] parts = relPath.split("/");
        for (String part : parts) {
            if (part.equals("__MACOSX") || part.equals(".DS_Store") || part.startsWith("._") || part.equals(".git")) {
                return true;
            }
        }
        return false;
    }
}
