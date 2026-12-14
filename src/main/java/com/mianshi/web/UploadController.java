package com.mianshi.web;

import com.mianshi.entity.UploadTask;
import com.mianshi.service.ChunkUploadService;
import lombok.RequiredArgsConstructor;
import org.springframework.web.bind.annotation.*;
import org.springframework.web.multipart.MultipartFile;

import java.util.List;
import java.util.Map;

@RestController
@RequestMapping("/api/upload")
@RequiredArgsConstructor
public class UploadController {

    private final ChunkUploadService chunkUploadService;

    @GetMapping("/check")
    public ChunkUploadService.CheckResult check(
            @RequestParam String fileHash,
            @RequestParam String fileName,
            @RequestParam long fileSize,
            @RequestParam int chunkSize,
            @RequestParam int totalChunks,
            @RequestParam(defaultValue = "0") Long folderId
    ) {
        return chunkUploadService.checkUpload(fileHash, fileName, fileSize, chunkSize, totalChunks, folderId);
    }

    @PostMapping("/chunk")
    public Map<String, Object> uploadChunk(
            @RequestParam String fileHash,
            @RequestParam int chunkIndex,
            @RequestParam("file") MultipartFile file
    ) {
        List<Integer> uploaded = chunkUploadService.saveChunk(fileHash, chunkIndex, file);
        return Map.of("success", true, "uploadedChunks", uploaded);
    }

    @PostMapping("/merge")
    public UploadTask merge(@RequestBody Map<String, String> body) {
        return chunkUploadService.mergeAndProcess(body.get("fileHash"));
    }

    @GetMapping("/task/{id}")
    public UploadTask getTask(@PathVariable Long id) {
        return chunkUploadService.getTask(id);
    }
}
