package com.mianshi.web;

import com.mianshi.auth.SessionKeys;
import com.mianshi.entity.ResumeDoc;
import com.mianshi.entity.ResumeVersion;
import com.mianshi.rag.DocumentParser;
import com.mianshi.resume.ResumeContent;
import com.mianshi.resume.ResumeExportService;
import com.mianshi.resume.ResumeService;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.http.HttpHeaders;
import org.springframework.http.MediaType;
import org.springframework.http.ResponseEntity;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.*;
import org.springframework.web.multipart.MultipartFile;

import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

@Slf4j
@Controller
@RequiredArgsConstructor
public class ResumeController {

    private final ResumeService resumeService;
    private final ResumeExportService exportService;
    private final DocumentParser documentParser;

    @GetMapping("/resume")
    public String resumePage(HttpSession session, Model model) {
        model.addAttribute("activeNav", "resume");
        model.addAttribute("nickname", session.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", session.getAttribute(SessionKeys.USERNAME));
        model.addAttribute("templates", ResumeService.TEMPLATES);
        return "resume";
    }

    @GetMapping("/api/resumes")
    @ResponseBody
    public Map<String, Object> listResumes(HttpSession session) {
        Long userId = (Long) session.getAttribute(SessionKeys.USER_ID);
        List<ResumeDoc> docs = resumeService.listByUser(userId);
        List<Map<String, Object>> items = new ArrayList<>();
        for (ResumeDoc d : docs) {
            List<ResumeVersion> versions = resumeService.listVersions(d.getId());
            Map<String, Object> m = new LinkedHashMap<>();
            m.put("doc", d);
            m.put("versions", versions.stream().map(v -> Map.of(
                    "id", v.getId(),
                    "versionNo", v.getVersionNo(),
                    "versionTag", v.getVersionTag() == null ? "" : v.getVersionTag(),
                    "sourceType", v.getSourceType(),
                    "changeSummary", v.getChangeSummary() == null ? "" : v.getChangeSummary(),
                    "templateCode", v.getTemplateCode(),
                    "themeColor", v.getThemeColor(),
                    "createdAt", v.getCreatedAt() == null ? "" : v.getCreatedAt()
            )).toList());
            items.add(m);
        }
        return Map.of("success", true, "items", items);
    }

    @GetMapping("/api/resumes/{id}")
    @ResponseBody
    public Map<String, Object> getResumeDetail(@PathVariable Long id) {
        ResumeDoc doc = resumeService.getResume(id);
        if (doc == null) {
            return Map.of("success", false, "message", "简历不存在");
        }
        ResumeVersion current = resumeService.getCurrentVersion(doc);
        ResumeContent content = current == null
                ? ResumeContent.createDefaultSample()
                : resumeService.parseContent(current.getContentJson());
        List<ResumeVersion> versions = resumeService.listVersions(id);

        Map<String, Object> resp = new LinkedHashMap<>();
        resp.put("success", true);
        resp.put("doc", doc);
        resp.put("currentVersion", current);
        resp.put("content", content);
        resp.put("plainText", content.toPlainText());
        resp.put("versions", versions);
        resp.put("optimizationLogs", resumeService.listOptimizationLogs(id));
        return resp;
    }

    @GetMapping("/api/resumes/{id}/versions/{versionId}")
    @ResponseBody
    public Map<String, Object> getVersionDetail(@PathVariable Long id, @PathVariable Long versionId) {
        ResumeVersion v = resumeService.getVersion(versionId);
        if (v == null || !Objects.equals(v.getResumeId(), id)) {
            return Map.of("success", false, "message", "版本不存在");
        }
        ResumeContent content = resumeService.parseContent(v.getContentJson());
        return Map.of(
                "success", true,
                "version", v,
                "content", content,
                "plainText", content.toPlainText()
        );
    }

    @PostMapping("/api/resumes")
    @ResponseBody
    public Map<String, Object> createResume(@RequestBody(required = false) Map<String, Object> body,
                                            HttpSession session) {
        Long userId = (Long) session.getAttribute(SessionKeys.USER_ID);
        Map<String, Object> req = body == null ? Map.of() : body;
        String title = String.valueOf(req.getOrDefault("title", "我的简历"));
        String targetRole = String.valueOf(req.getOrDefault("targetRole", "Java 后端开发工程师"));
        String targetJd = String.valueOf(req.getOrDefault("targetJd", ""));
        String templateCode = String.valueOf(req.getOrDefault("templateCode", "modern-minimal"));
        String themeColor = String.valueOf(req.getOrDefault("themeColor", "#2563eb"));

        ResumeDoc doc = resumeService.createResume(
                userId, title, targetRole, targetJd, templateCode, themeColor,
                ResumeContent.createDefaultSample(), "MANUAL_SAVE", "初始版本", "创建示例简历"
        );
        return Map.of("success", true, "id", doc.getId(), "doc", doc);
    }

    @PutMapping("/api/resumes/{id}/draft")
    @ResponseBody
    public Map<String, Object> saveDraft(@PathVariable Long id, @RequestBody DraftSaveRequest req) {
        ResumeVersion updated = resumeService.updateCurrentDraft(
                id, req.title, req.targetRole, req.targetJd, req.templateCode, req.themeColor, req.content);
        return Map.of("success", true, "version", updated);
    }

    @PostMapping("/api/resumes/{id}/versions")
    @ResponseBody
    public Map<String, Object> createVersion(@PathVariable Long id, @RequestBody VersionCreateRequest req) {
        ResumeVersion created = resumeService.createNewVersion(
                id, req.content, req.templateCode, req.themeColor,
                "MANUAL_SAVE", req.versionTag, req.changeSummary);
        return Map.of("success", true, "version", created);
    }

    @GetMapping("/api/resumes/{id}/versions/diff")
    @ResponseBody
    public Map<String, Object> diffVersions(@PathVariable Long id,
                                            @RequestParam Long v1,
                                            @RequestParam Long v2) {
        return Map.of("success", true, "diff", resumeService.diffVersions(id, v1, v2));
    }

    @PostMapping("/api/resumes/{id}/versions/{versionId}/rollback")
    @ResponseBody
    public Map<String, Object> rollbackVersion(@PathVariable Long id, @PathVariable Long versionId) {
        ResumeVersion newVer = resumeService.rollbackToVersion(id, versionId);
        return Map.of("success", true, "version", newVer);
    }

    @DeleteMapping("/api/resumes/{id}")
    @ResponseBody
    public Map<String, Object> deleteResume(@PathVariable Long id) {
        resumeService.deleteResume(id);
        return Map.of("success", true);
    }

    @PostMapping("/api/resumes/ai-generate")
    @ResponseBody
    public Map<String, Object> aiGenerate(@RequestBody Map<String, String> body, HttpSession session) {
        Long userId = (Long) session.getAttribute(SessionKeys.USER_ID);
        ResumeDoc doc = resumeService.generateWithAi(
                userId,
                body.getOrDefault("title", ""),
                body.getOrDefault("targetRole", ""),
                body.getOrDefault("targetJd", ""),
                body.getOrDefault("rawBackground", ""),
                body.getOrDefault("templateCode", "modern-minimal"),
                body.getOrDefault("themeColor", "#2563eb")
        );
        return Map.of("success", true, "id", doc.getId(), "doc", doc);
    }

    @PostMapping("/api/resumes/import")
    @ResponseBody
    public Map<String, Object> importResumeFile(@RequestParam("file") MultipartFile file,
                                                @RequestParam(value = "targetRole", required = false, defaultValue = "") String targetRole,
                                                @RequestParam(value = "targetJd", required = false, defaultValue = "") String targetJd,
                                                HttpSession session) {
        Long userId = (Long) session.getAttribute(SessionKeys.USER_ID);
        String origName = file.getOriginalFilename() == null ? "resume.txt" : file.getOriginalFilename();
        String ext = documentParser.getExtension(origName);
        try {
            Path tmp = Files.createTempFile("resume_import_", "." + ext);
            try {
                file.transferTo(tmp);
                ResumeDoc doc = resumeService.importFromFile(userId, tmp, origName, targetRole, targetJd);
                return Map.of("success", true, "id", doc.getId(), "doc", doc);
            } finally {
                Files.deleteIfExists(tmp);
            }
        } catch (Exception e) {
            log.error("Import resume failed", e);
            return Map.of("success", false, "message", "导入简历失败：" + e.getMessage());
        }
    }

    @PostMapping("/api/resumes/{id}/ai-optimize")
    @ResponseBody
    public Map<String, Object> aiOptimize(@PathVariable Long id, @RequestBody Map<String, String> body) {
        ResumeService.OptimizationResult result = resumeService.optimizeWithAi(
                id, body.get("targetRole"), body.get("targetJd"));
        return Map.of("success", true, "result", result);
    }

    @PostMapping("/api/resumes/{id}/apply-suggestions")
    @ResponseBody
    public Map<String, Object> applySuggestions(@PathVariable Long id, @RequestBody ApplySuggestionsRequest req) {
        ResumeVersion newVer = resumeService.applySuggestions(id, req.logId, req.selectedIds, req.versionTag);
        return Map.of("success", true, "version", newVer);
    }

    @PostMapping(value = "/api/resumes/preview-html", produces = MediaType.TEXT_HTML_VALUE)
    @ResponseBody
    public String previewHtml(@RequestBody PreviewHtmlRequest req) {
        ResumeContent content = req.content == null ? ResumeContent.createDefaultSample() : req.content;
        return exportService.renderXhtml(req.title, content, req.templateCode, req.themeColor);
    }

    @GetMapping("/api/resumes/{id}/export")
    public ResponseEntity<byte[]> exportResume(
            @PathVariable Long id,
            @RequestParam(defaultValue = "pdf") String format,
            @RequestParam(required = false) Long versionId
    ) {
        ResumeDoc doc = resumeService.getResume(id);
        if (doc == null) {
            return ResponseEntity.notFound().build();
        }
        ResumeVersion version = versionId != null ? resumeService.getVersion(versionId) : resumeService.getCurrentVersion(doc);
        if (version == null) {
            return ResponseEntity.notFound().build();
        }

        String baseFilename = doc.getTitle() + "_v" + version.getVersionNo();
        byte[] bytes;
        String ext;
        MediaType mediaType;

        switch (format.toLowerCase()) {
            case "docx" -> {
                bytes = exportService.exportDocx(doc, version);
                ext = "docx";
                mediaType = MediaType.parseMediaType("application/vnd.openxmlformats-officedocument.wordprocessingml.document");
            }
            case "md", "markdown" -> {
                bytes = exportService.exportMarkdown(doc, version);
                ext = "md";
                mediaType = MediaType.parseMediaType("text/markdown; charset=UTF-8");
            }
            case "html" -> {
                bytes = exportService.exportHtml(doc, version).getBytes(StandardCharsets.UTF_8);
                ext = "html";
                mediaType = MediaType.TEXT_HTML;
            }
            default -> {
                bytes = exportService.exportPdf(doc, version);
                ext = "pdf";
                mediaType = MediaType.APPLICATION_PDF;
            }
        }

        String encoded = URLEncoder.encode(baseFilename + "." + ext, StandardCharsets.UTF_8).replace("+", "%20");
        return ResponseEntity.ok()
                .header(HttpHeaders.CONTENT_DISPOSITION, "attachment; filename*=UTF-8''" + encoded)
                .contentType(mediaType)
                .body(bytes);
    }

    public static class DraftSaveRequest {
        public String title;
        public String targetRole;
        public String targetJd;
        public String templateCode;
        public String themeColor;
        public ResumeContent content;
    }

    public static class VersionCreateRequest {
        public String templateCode;
        public String themeColor;
        public String versionTag;
        public String changeSummary;
        public ResumeContent content;
    }

    public static class ApplySuggestionsRequest {
        public Long logId;
        public List<String> selectedIds;
        public String versionTag;
    }

    public static class PreviewHtmlRequest {
        public String title;
        public String templateCode;
        public String themeColor;
        public ResumeContent content;
    }
}
