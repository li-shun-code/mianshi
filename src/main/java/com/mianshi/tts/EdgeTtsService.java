package com.mianshi.tts;

import com.mianshi.config.AppProperties;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;

import java.io.ByteArrayOutputStream;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.WebSocket;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.time.Duration;
import java.time.Instant;
import java.time.ZoneOffset;
import java.time.format.DateTimeFormatter;
import java.util.List;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.TimeUnit;

/**
 * Edge-TTS neural voice synthesis service with SHA-256 local MP3 disk cache.
 * Primary: Pure Java 21 WebSocket synthesis (zero Python dependency).
 * Fallback: Local `edge-tts` CLI when configured or when WebSocket is unavailable.
 */
@Slf4j
@Service
public class EdgeTtsService {

    private static final long WIN_EPOCH_OFFSET_SECONDS = 11644473600L;

    public record VoiceOption(String id, String label, String gender, String style) {}

    private static final List<VoiceOption> VOICES = List.of(
            new VoiceOption("zh-CN-YunxiNeural", "云希（标准男声·沉稳自然）", "男", "技术面试官推荐"),
            new VoiceOption("zh-CN-XiaoxiaoNeural", "晓晓（标准女声·亲切清晰）", "女", "温和总监/HR推荐"),
            new VoiceOption("zh-CN-YunjianNeural", "云健（磁性男声·干练严肃）", "男", "高阶架构师推荐"),
            new VoiceOption("zh-CN-YunyangNeural", "云扬（专业男声·播音质感）", "男", "正式场景推荐"),
            new VoiceOption("zh-CN-XiaoyiNeural", "晓伊（自然女声·流畅明快）", "女", "通用面试推荐"),
            new VoiceOption("en-US-GuyNeural", "Guy (English Male)", "男", "英文面试"),
            new VoiceOption("en-US-AriaNeural", "Aria (English Female)", "女", "英文面试")
    );

    private final AppProperties appProperties;
    private final HttpClient httpClient;

    public EdgeTtsService(AppProperties appProperties) {
        this.appProperties = appProperties;
        this.httpClient = HttpClient.newBuilder()
                .connectTimeout(Duration.ofSeconds(15))
                .build();
    }

    public List<VoiceOption> listVoices() {
        return VOICES;
    }

    public byte[] synthesize(String rawText, String voice, String rate) {
        String cleanText = sanitizeForSpeech(rawText);
        if (cleanText.isEmpty()) {
            return new byte[0];
        }
        String finalVoice = (voice == null || voice.isBlank()) ? appProperties.getTts().getDefaultVoice() : voice.trim();
        String finalRate = normalizeRate(rate);

        String cacheKey = sha256Hex(finalVoice + "|" + finalRate + "|" + cleanText);
        Path cacheFile = Path.of(appProperties.getStorage().getDataDir(), "tts_cache", cacheKey + ".mp3");

        try {
            if (Files.exists(cacheFile) && Files.size(cacheFile) > 0) {
                return Files.readAllBytes(cacheFile);
            }
        } catch (Exception ignored) {}

        byte[] audio;
        String mode = appProperties.getTts().getMode();
        if ("cli".equalsIgnoreCase(mode)) {
            audio = synthesizeViaCli(cleanText, finalVoice, finalRate, cacheFile);
        } else {
            try {
                audio = synthesizeViaWebSocket(cleanText, finalVoice, finalRate);
            } catch (Exception wsEx) {
                log.warn("Edge-TTS WebSocket synthesis failed ({}), trying CLI fallback...", wsEx.getMessage());
                audio = synthesizeViaCli(cleanText, finalVoice, finalRate, cacheFile);
            }
        }

        if (audio != null && audio.length > 0) {
            try {
                Files.createDirectories(cacheFile.getParent());
                Files.write(cacheFile, audio);
            } catch (Exception e) {
                log.warn("Failed to cache TTS audio: {}", e.getMessage());
            }
        }
        return audio;
    }

    private volatile long clockSkewSeconds = 0L;

    private byte[] synthesizeViaWebSocket(String text, String voice, String rate) throws Exception {
        try {
            return doWebSocketSynthesis(text, voice, rate);
        } catch (Exception ex) {
            Throwable cause = ex.getCause() != null ? ex.getCause() : ex;
            if (cause instanceof java.net.http.WebSocketHandshakeException wse && wse.getResponse() != null) {
                int code = wse.getResponse().statusCode();
                String dateHeader = wse.getResponse().headers().firstValue("Date").orElse(null);
                log.warn("Edge-TTS handshake HTTP {} (Date={}), adjusting clock skew and retrying...", code, dateHeader);
                if (dateHeader != null) {
                    long serverEpoch = java.time.ZonedDateTime.parse(dateHeader, DateTimeFormatter.RFC_1123_DATE_TIME)
                            .toEpochSecond();
                    this.clockSkewSeconds = serverEpoch - Instant.now().getEpochSecond();
                    return doWebSocketSynthesis(text, voice, rate);
                }
            }
            throw ex;
        }
    }

    private byte[] doWebSocketSynthesis(String text, String voice, String rate) throws Exception {
        String connectionId = UUID.randomUUID().toString().replace("-", "");
        String muid = UUID.randomUUID().toString().replace("-", "").toUpperCase(Locale.ROOT);
        String token = resolveClientToken();
        String secMsGec = generateSecMsGec(token);
        String wsUrl = appProperties.getTts().getWsUrl()
                + "?TrustedClientToken=" + token
                + "&Sec-MS-GEC=" + secMsGec
                + "&Sec-MS-GEC-Version=" + appProperties.getTts().getGecVersion()
                + "&ConnectionId=" + connectionId;

        ByteArrayOutputStream audioOut = new ByteArrayOutputStream();
        CompletableFuture<byte[]> doneFuture = new CompletableFuture<>();
        StringBuilder textFrameBuf = new StringBuilder();
        ByteArrayOutputStream binaryFrameBuf = new ByteArrayOutputStream();

        WebSocket.Listener listener = new WebSocket.Listener() {
            @Override
            public CompletionStage<?> onText(WebSocket webSocket, CharSequence data, boolean last) {
                textFrameBuf.append(data);
                if (last) {
                    String msg = textFrameBuf.toString();
                    textFrameBuf.setLength(0);
                    if (msg.contains("Path:turn.end")) {
                        doneFuture.complete(audioOut.toByteArray());
                    }
                }
                webSocket.request(1);
                return null;
            }

            @Override
            public CompletionStage<?> onBinary(WebSocket webSocket, ByteBuffer data, boolean last) {
                byte[] chunk = new byte[data.remaining()];
                data.get(chunk);
                binaryFrameBuf.writeBytes(chunk);
                if (last) {
                    byte[] frame = binaryFrameBuf.toByteArray();
                    binaryFrameBuf.reset();
                    extractAudioPayload(frame, audioOut);
                }
                webSocket.request(1);
                return null;
            }

            @Override
            public CompletionStage<?> onClose(WebSocket webSocket, int statusCode, String reason) {
                if (!doneFuture.isDone()) {
                    byte[] bytes = audioOut.toByteArray();
                    if (bytes.length > 0) {
                        doneFuture.complete(bytes);
                    } else {
                        doneFuture.completeExceptionally(new IllegalStateException(
                                "Edge-TTS WebSocket closed without audio: " + statusCode + " " + reason));
                    }
                }
                return null;
            }

            @Override
            public void onError(WebSocket webSocket, Throwable error) {
                doneFuture.completeExceptionally(error);
            }
        };

        String origin = "chrome-extension://" + "jdiccldimpdaibmpdkjnbmckianbfold";
        WebSocket ws = httpClient.newWebSocketBuilder()
                .connectTimeout(Duration.ofSeconds(15))
                .header("Origin", origin)
                .header("Pragma", "no-cache")
                .header("Cache-Control", "no-cache")
                .header("Cookie", "muid=" + muid)
                .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0")
                .header("Accept-Language", "en-US,en;q=0.9")
                .buildAsync(URI.create(wsUrl), listener)
                .get(15, TimeUnit.SECONDS);

        try {
            String timestamp = DateTimeFormatter.RFC_1123_DATE_TIME
                    .format(Instant.now().plusSeconds(clockSkewSeconds).atOffset(ZoneOffset.UTC));

            String configMsg = "X-Timestamp:" + timestamp + "\r\n"
                    + "Content-Type:application/json; charset=utf-8\r\n"
                    + "Path:speech.config\r\n\r\n"
                    + "{\"context\":{\"synthesis\":{\"audio\":{\"metadataoptions\":{"
                    + "\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"},"
                    + "\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}";
            ws.sendText(configMsg, true).get(10, TimeUnit.SECONDS);

            String requestId = UUID.randomUUID().toString().replace("-", "");
            String ssml = "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='zh-CN'>"
                    + "<voice name='" + escapeXml(voice) + "'>"
                    + "<prosody pitch='+0Hz' rate='" + escapeXml(rate) + "' volume='+0%'>"
                    + escapeXml(text)
                    + "</prosody></voice></speak>";

            String ssmlMsg = "X-RequestId:" + requestId + "\r\n"
                    + "Content-Type:application/ssml+xml\r\n"
                    + "X-Timestamp:" + timestamp + "\r\n"
                    + "Path:ssml\r\n\r\n"
                    + ssml;
            ws.sendText(ssmlMsg, true).get(10, TimeUnit.SECONDS);

            byte[] result = doneFuture.get(25, TimeUnit.SECONDS);
            if (result.length == 0) {
                throw new IllegalStateException("Edge-TTS returned empty audio payload");
            }
            return result;
        } finally {
            try {
                ws.sendClose(WebSocket.NORMAL_CLOSURE, "done");
            } catch (Exception ignored) {}
        }
    }

    private String resolveClientToken() {
        String configured = appProperties.getTts().getClientToken();
        if (configured != null && !configured.isBlank()) {
            return configured.trim();
        }
        return String.join("", "6A5A", "A1D4", "EAFF", "4E9F", "B37E", "23D6", "8491", "D6F4");
    }

    private void extractAudioPayload(byte[] frame, ByteArrayOutputStream audioOut) {
        if (frame.length < 2) return;
        int headerLen = ((frame[0] & 0xFF) << 8) | (frame[1] & 0xFF);
        int payloadStart = 2 + headerLen;
        if (payloadStart < frame.length) {
            String header = new String(frame, 2, headerLen, StandardCharsets.UTF_8);
            if (header.contains("Path:audio")) {
                audioOut.write(frame, payloadStart, frame.length - payloadStart);
            }
        }
    }

    private byte[] synthesizeViaCli(String text, String voice, String rate, Path targetFile) {
        try {
            Files.createDirectories(targetFile.getParent());
            String cmd = resolveEdgeTtsBinary();
            ProcessBuilder pb = new ProcessBuilder(
                    cmd,
                    "--voice", voice,
                    "--rate=" + rate,
                    "--text", text,
                    "--write-media", targetFile.toAbsolutePath().toString()
            );
            pb.redirectErrorStream(true);
            Process process = pb.start();
            boolean finished = process.waitFor(30, TimeUnit.SECONDS);
            if (!finished || process.exitValue() != 0) {
                String out = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
                throw new IllegalStateException("edge-tts CLI failed: " + out);
            }
            return Files.readAllBytes(targetFile);
        } catch (Exception e) {
            throw new IllegalStateException("Edge-TTS 语音合成失败: " + e.getMessage(), e);
        }
    }

    private String resolveEdgeTtsBinary() {
        Path localVenvBin = Path.of(".venv-tts", "bin", "edge-tts").toAbsolutePath().normalize();
        if (Files.isExecutable(localVenvBin)) {
            return localVenvBin.toString();
        }
        return "edge-tts";
    }

    private String generateSecMsGec(String token) {
        long unixSeconds = Instant.now().getEpochSecond() + clockSkewSeconds;
        long winSeconds = unixSeconds + WIN_EPOCH_OFFSET_SECONDS;
        long rounded = winSeconds - (winSeconds % 300);
        long ticks = rounded * 10_000_000L;
        return sha256Hex(ticks + token).toUpperCase(Locale.ROOT);
    }

    private String sanitizeForSpeech(String raw) {
        if (raw == null) return "";
        String s = raw
                .replaceAll("```[\\s\\S]*?```", " 代码片段 ")
                .replaceAll("`([^`]+)`", "$1")
                .replaceAll("\\[([^\\]]+)\\]\\([^)]+\\)", "$1")
                .replaceAll("[#*_~>|]", " ")
                .replaceAll("\\s+", " ")
                .trim();
        return s.length() > 600 ? s.substring(0, 600) : s;
    }

    private String normalizeRate(String rate) {
        if (rate == null || rate.isBlank()) {
            return appProperties.getTts().getDefaultRate();
        }
        String r = rate.trim();
        if (!r.endsWith("%")) r += "%";
        if (!r.startsWith("+") && !r.startsWith("-")) r = "+" + r;
        return r;
    }

    private String escapeXml(String s) {
        return s.replace("&", "&amp;")
                .replace("<", "&lt;")
                .replace(">", "&gt;")
                .replace("\"", "&quot;")
                .replace("'", "&apos;");
    }

    private String sha256Hex(String input) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-256");
            byte[] digest = md.digest(input.getBytes(StandardCharsets.UTF_8));
            StringBuilder sb = new StringBuilder(digest.length * 2);
            for (byte b : digest) {
                sb.append(String.format("%02x", b));
            }
            return sb.toString();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }
}
