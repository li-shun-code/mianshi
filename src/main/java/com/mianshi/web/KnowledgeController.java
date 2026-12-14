package com.mianshi.web;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.auth.SessionKeys;
import com.mianshi.entity.KnowledgeChunk;
import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.entity.KnowledgeFolder;
import com.mianshi.mapper.KnowledgeChunkMapper;
import com.mianshi.mapper.KnowledgeDocMapper;
import com.mianshi.rag.VectorlessRagService;
import com.mianshi.service.KnowledgeFolderService;
import jakarta.servlet.http.HttpSession;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.*;

import java.util.List;
import java.util.Map;

@Controller
@RequiredArgsConstructor
public class KnowledgeController {

    private final KnowledgeFolderService folderService;
    private final KnowledgeDocMapper docMapper;
    private final KnowledgeChunkMapper chunkMapper;
    private final VectorlessRagService ragService;

    @GetMapping("/knowledge")
    public String knowledgePage(HttpSession session, Model model) {
        model.addAttribute("activeNav", "knowledge");
        model.addAttribute("nickname", session.getAttribute(SessionKeys.NICKNAME));
        model.addAttribute("username", session.getAttribute(SessionKeys.USERNAME));
        return "knowledge";
    }

    @GetMapping("/api/knowledge/tree")
    @ResponseBody
    public Map<String, Object> getTree() {
        List<KnowledgeFolderService.FolderTreeNode> tree = folderService.getFolderTree();
        Long totalDocs = docMapper.selectCount(new LambdaQueryWrapper<>());
        return Map.of("tree", tree, "totalDocs", totalDocs);
    }

    @PostMapping("/api/knowledge/folders")
    @ResponseBody
    public KnowledgeFolder createFolder(@RequestBody Map<String, Object> body) {
        Long parentId = body.get("parentId") == null ? 0L : Long.parseLong(body.get("parentId").toString());
        String name = body.getOrDefault("name", "").toString();
        return folderService.createFolder(parentId, name, null);
    }

    @PutMapping("/api/knowledge/folders/{id}")
    @ResponseBody
    public KnowledgeFolder renameFolder(@PathVariable Long id, @RequestBody Map<String, String> body) {
        return folderService.renameFolder(id, body.getOrDefault("name", ""));
    }

    @DeleteMapping("/api/knowledge/folders/{id}")
    @ResponseBody
    public Map<String, Object> deleteFolder(@PathVariable Long id) {
        folderService.deleteFolderRecursive(id);
        return Map.of("success", true);
    }

    @GetMapping("/api/knowledge/docs")
    @ResponseBody
    public List<KnowledgeDoc> listDocs(@RequestParam(required = false) Long folderId) {
        LambdaQueryWrapper<KnowledgeDoc> wrapper = new LambdaQueryWrapper<KnowledgeDoc>()
                .orderByDesc(KnowledgeDoc::getId);
        if (folderId != null && folderId > 0) {
            List<Long> folderIds = folderService.collectDescendantFolderIds(folderId);
            wrapper.in(KnowledgeDoc::getFolderId, folderIds);
        }
        return docMapper.selectList(wrapper);
    }

    @GetMapping("/api/knowledge/docs/{id}/chunks")
    @ResponseBody
    public Map<String, Object> getDocChunks(@PathVariable Long id) {
        KnowledgeDoc doc = docMapper.selectById(id);
        List<KnowledgeChunk> chunks = chunkMapper.selectList(
                new LambdaQueryWrapper<KnowledgeChunk>()
                        .eq(KnowledgeChunk::getDocId, id)
                        .orderByAsc(KnowledgeChunk::getChunkIndex)
        );
        return Map.of("doc", doc, "chunks", chunks);
    }

    @DeleteMapping("/api/knowledge/docs/{id}")
    @ResponseBody
    public Map<String, Object> deleteDoc(@PathVariable Long id) {
        folderService.deleteDocument(id);
        return Map.of("success", true);
    }

    @PostMapping("/api/knowledge/search")
    @ResponseBody
    public VectorlessRagService.RagSearchResult search(@RequestBody Map<String, Object> body) {
        String query = body.getOrDefault("query", "").toString();
        boolean expand = Boolean.parseBoolean(String.valueOf(body.getOrDefault("expandWithLlm", true)));
        int topK = body.get("topK") == null ? 5 : Integer.parseInt(body.get("topK").toString());
        Long folderId = body.get("folderId") == null || body.get("folderId").toString().isBlank()
                ? null : Long.parseLong(body.get("folderId").toString());
        List<Long> allowedDocIds = (folderId != null && folderId > 0)
                ? folderService.listDescendantDocIds(folderId)
                : null;
        return ragService.search(query, allowedDocIds, topK, expand);
    }
}
