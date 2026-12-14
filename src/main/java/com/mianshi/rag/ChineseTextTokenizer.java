package com.mianshi.rag;

import org.springframework.stereotype.Component;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Lightweight zero-dependency Chinese + English hybrid tokenizer for SQLite FTS5.
 * Produces lowercase ASCII tokens + CJK bigrams (and single CJK chars for short terms)
 * while stripping common Chinese stop words.
 */
@Component
public class ChineseTextTokenizer {

    private static final Pattern SEGMENT_PATTERN = Pattern.compile("[\\p{IsHan}]+|[a-zA-Z0-9_+#.-]+");
    private static final Set<Character> STOP_CHARS = Set.of(
            '的', '了', '在', '是', '我', '有', '和', '就', '不', '人', '都', '一', '个', '上', '也',
            '很', '到', '说', '要', '去', '你', '会', '着', '没', '看', '好', '自', '己', '这', '那',
            '吗', '呢', '吧', '啊', '呀', '哦', '与', '及', '或', '而', '被', '把', '给', '让', '对'
    );

    public String tokenizeForIndex(String text) {
        if (text == null || text.isBlank()) {
            return "";
        }
        List<String> tokens = extractTokens(text, false);
        return String.join(" ", tokens);
    }

    /**
     * Builds a safe FTS5 MATCH query string using OR across deduplicated tokens.
     */
    public String buildFtsQuery(String queryText, List<String> extraKeywords) {
        Set<String> terms = new LinkedHashSet<>();
        if (queryText != null && !queryText.isBlank()) {
            terms.addAll(extractTokens(queryText, true));
        }
        if (extraKeywords != null) {
            for (String kw : extraKeywords) {
                if (kw != null && !kw.isBlank()) {
                    terms.addAll(extractTokens(kw, true));
                }
            }
        }
        if (terms.isEmpty()) {
            return "";
        }
        // Cap query terms so FTS5 stays super fast
        List<String> quoted = terms.stream()
                .limit(28)
                .map(t -> "\"" + t.replace("\"", "") + "\"")
                .toList();
        return String.join(" OR ", quoted);
    }

    public List<String> extractTokens(String text, boolean deduplicate) {
        List<String> result = new ArrayList<>();
        Set<String> seen = deduplicate ? new LinkedHashSet<>() : null;
        Matcher matcher = SEGMENT_PATTERN.matcher(text);
        while (matcher.find()) {
            String seg = matcher.group();
            if (isHan(seg.charAt(0))) {
                // Filter stop chars for query mode; keep bigrams across non-stop runs
                StringBuilder clean = new StringBuilder();
                for (int i = 0; i < seg.length(); i++) {
                    char c = seg.charAt(i);
                    if (!STOP_CHARS.contains(c)) {
                        clean.append(c);
                    } else if (!clean.isEmpty()) {
                        emitCjkTokens(clean.toString(), result, seen);
                        clean.setLength(0);
                    }
                }
                if (!clean.isEmpty()) {
                    emitCjkTokens(clean.toString(), result, seen);
                }
            } else {
                String lower = seg.toLowerCase().replaceAll("^[._-]+|[._-]+$", "");
                if (lower.length() >= 2 || (lower.length() == 1 && Character.isLetter(lower.charAt(0)))) {
                    addToken(lower, result, seen);
                }
            }
        }
        return result;
    }

    private void emitCjkTokens(String run, List<String> result, Set<String> seen) {
        if (run.length() == 1) {
            addToken(run, result, seen);
            return;
        }
        for (int i = 0; i < run.length() - 1; i++) {
            addToken(run.substring(i, i + 2), result, seen);
        }
    }

    private void addToken(String token, List<String> result, Set<String> seen) {
        if (seen == null || seen.add(token)) {
            result.add(token);
        }
    }

    private boolean isHan(char c) {
        return Character.UnicodeScript.of(c) == Character.UnicodeScript.HAN;
    }
}
