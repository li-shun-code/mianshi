package com.mianshi.rag;

import org.springframework.stereotype.Component;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Splits markdown / plain text documents along heading boundaries while preserving
 * the full directory + heading path and generating a table of contents.
 */
@Component
public class StructuralChunker {

    private static final Pattern HEADING_PATTERN = Pattern.compile("^(#{1,4})\\s+(.+?)\\s*#*$");
    private static final int TARGET_CHUNK_CHARS = 650;
    private static final int OVERLAP_CHARS = 80;

    public record ChunkDraft(int chunkIndex, String headingPath, String content) {}

    public record ChunkingResult(List<String> toc, List<ChunkDraft> chunks) {}

    private record HeadingLevel(int level, String title) {}

    public ChunkingResult chunk(String docPathPrefix, String rawText) {
        String normalized = rawText == null ? "" : rawText.replace("\r\n", "\n").replace("\r", "\n");
        String[] lines = normalized.split("\n");

        List<String> toc = new ArrayList<>();
        List<ChunkDraft> chunks = new ArrayList<>();
        Deque<HeadingLevel> headingStack = new ArrayDeque<>();
        StringBuilder sectionBuffer = new StringBuilder();
        boolean inCodeFence = false;

        for (String line : lines) {
            String trimmed = line.trim();
            if (trimmed.startsWith("```")) {
                inCodeFence = !inCodeFence;
            }

            if (!inCodeFence) {
                Matcher m = HEADING_PATTERN.matcher(trimmed);
                if (m.matches()) {
                    flushSection(docPathPrefix, headingStack, sectionBuffer, chunks);
                    int level = m.group(1).length();
                    String title = m.group(2).trim();
                    while (!headingStack.isEmpty() && headingStack.peekLast().level() >= level) {
                        headingStack.removeLast();
                    }
                    headingStack.addLast(new HeadingLevel(level, title));
                    toc.add("  ".repeat(level - 1) + title);
                    sectionBuffer.append(trimmed).append('\n');
                    continue;
                }
            }
            sectionBuffer.append(line).append('\n');
        }
        flushSection(docPathPrefix, headingStack, sectionBuffer, chunks);

        return new ChunkingResult(toc, chunks);
    }

    private void flushSection(
            String docPathPrefix,
            Deque<HeadingLevel> headingStack,
            StringBuilder buffer,
            List<ChunkDraft> out
    ) {
        String text = buffer.toString().trim();
        buffer.setLength(0);
        if (text.isEmpty()) {
            return;
        }
        String headingPath = buildHeadingPath(docPathPrefix, headingStack);
        if (text.length() <= TARGET_CHUNK_CHARS) {
            out.add(new ChunkDraft(out.size(), headingPath, text));
            return;
        }

        // Split long sections along paragraph / newline boundaries with overlap
        int start = 0;
        while (start < text.length()) {
            int end = Math.min(text.length(), start + TARGET_CHUNK_CHARS);
            if (end < text.length()) {
                int splitAt = findNaturalBreak(text, start, end);
                if (splitAt > start + 200) {
                    end = splitAt;
                }
            }
            String piece = text.substring(start, end).trim();
            if (!piece.isEmpty()) {
                out.add(new ChunkDraft(out.size(), headingPath, piece));
            }
            if (end >= text.length()) {
                break;
            }
            start = Math.max(start + 1, end - OVERLAP_CHARS);
        }
    }

    private int findNaturalBreak(String text, int start, int end) {
        int doubleNewline = text.lastIndexOf("\n\n", end);
        if (doubleNewline > start + 200) {
            return doubleNewline;
        }
        int newline = text.lastIndexOf('\n', end);
        if (newline > start + 200) {
            return newline;
        }
        for (int i = end - 1; i > start + 200; i--) {
            char c = text.charAt(i);
            if (c == '。' || c == '！' || c == '？' || c == '.' || c == ';') {
                return i + 1;
            }
        }
        return end;
    }

    private String buildHeadingPath(String docPathPrefix, Deque<HeadingLevel> stack) {
        StringBuilder sb = new StringBuilder(docPathPrefix == null ? "" : docPathPrefix);
        for (HeadingLevel h : stack) {
            if (!sb.isEmpty()) {
                sb.append(" > ");
            }
            sb.append(h.title());
        }
        return sb.toString();
    }
}
