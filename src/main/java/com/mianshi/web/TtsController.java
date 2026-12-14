package com.mianshi.web;

import com.mianshi.tts.EdgeTtsService;
import lombok.RequiredArgsConstructor;
import org.springframework.http.CacheControl;
import org.springframework.http.HttpHeaders;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.web.bind.annotation.*;

import java.util.List;
import java.util.concurrent.TimeUnit;

@RestController
@RequestMapping("/api/tts")
@RequiredArgsConstructor
public class TtsController {

    private final EdgeTtsService edgeTtsService;

    @GetMapping("/voices")
    public List<EdgeTtsService.VoiceOption> voices() {
        return edgeTtsService.listVoices();
    }

    @GetMapping("/speak")
    public ResponseEntity<byte[]> speak(
            @RequestParam String text,
            @RequestParam(required = false) String voice,
            @RequestParam(required = false) String rate
    ) {
        byte[] mp3 = edgeTtsService.synthesize(text, voice, rate);
        return ResponseEntity.ok()
                .cacheControl(CacheControl.maxAge(1, TimeUnit.DAYS))
                .header(HttpHeaders.CONTENT_TYPE, "audio/mpeg")
                .contentType(MediaType.parseMediaType("audio/mpeg"))
                .body(mp3);
    }
}
