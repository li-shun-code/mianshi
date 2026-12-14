package com.mianshi.service;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.mianshi.entity.Interviewer;
import com.mianshi.entity.InterviewerKnowledgeRel;
import com.mianshi.entity.KnowledgeDoc;
import com.mianshi.mapper.InterviewerKnowledgeRelMapper;
import com.mianshi.mapper.InterviewerMapper;
import com.mianshi.mapper.KnowledgeDocMapper;
import lombok.Builder;
import lombok.Data;
import lombok.RequiredArgsConstructor;
import org.springframework.stereotype.Service;

import java.util.*;

@Service
@RequiredArgsConstructor
public class InterviewerService {

    private final InterviewerMapper interviewerMapper;
    private final InterviewerKnowledgeRelMapper relMapper;
    private final KnowledgeFolderService folderService;
    private final KnowledgeDocMapper docMapper;

    @Data
    @Builder
    public static class InterviewerView {
        private Long id;
        private String name;
        private String roleTitle;
        private String difficulty;
        private String avatarEmoji;
        private String systemPrompt;
        private List<String> dimensions;
        private Integer maxRounds;
        private String ttsVoice;
        private String ttsRate;
        private List<Long> boundFolderIds;
        private List<Long> boundDocIds;
        private int resolvedDocCount;
    }

    @Data
    public static class InterviewerSaveRequest {
        private String name;
        private String roleTitle;
        private String difficulty;
        private String avatarEmoji;
        private String systemPrompt;
        private List<String> dimensions;
        private Integer maxRounds;
        private String ttsVoice;
        private String ttsRate;
        private List<Long> boundFolderIds;
        private List<Long> boundDocIds;
    }

    public List<InterviewerView> listAllViews() {
        List<Interviewer> list = interviewerMapper.selectList(
                new LambdaQueryWrapper<Interviewer>().orderByAsc(Interviewer::getId)
        );
        return list.stream().map(this::toView).toList();
    }

    public InterviewerView getView(Long id) {
        Interviewer entity = interviewerMapper.selectById(id);
        if (entity == null) {
            throw new IllegalArgumentException("面试官不存在");
        }
        return toView(entity);
    }

    public InterviewerView create(InterviewerSaveRequest req) {
        validateRequest(req);
        Interviewer entity = Interviewer.builder()
                .name(req.getName().trim())
                .roleTitle(defaultStr(req.getRoleTitle(), "技术面试官"))
                .difficulty(defaultStr(req.getDifficulty(), "中级"))
                .avatarEmoji(defaultStr(req.getAvatarEmoji(), "🧑‍💻"))
                .systemPrompt(req.getSystemPrompt().trim())
                .dimensions(cleanDimensions(req.getDimensions()))
                .maxRounds(req.getMaxRounds() != null && req.getMaxRounds() > 0 ? req.getMaxRounds() : 10)
                .ttsVoice(defaultStr(req.getTtsVoice(), "zh-CN-YunxiNeural"))
                .ttsRate(defaultStr(req.getTtsRate(), "+0%"))
                .build();
        interviewerMapper.insert(entity);
        saveBindings(entity.getId(), req.getBoundFolderIds(), req.getBoundDocIds());
        return toView(entity);
    }

    public InterviewerView update(Long id, InterviewerSaveRequest req) {
        validateRequest(req);
        Interviewer entity = interviewerMapper.selectById(id);
        if (entity == null) {
            throw new IllegalArgumentException("面试官不存在");
        }
        entity.setName(req.getName().trim());
        entity.setRoleTitle(defaultStr(req.getRoleTitle(), "技术面试官"));
        entity.setDifficulty(defaultStr(req.getDifficulty(), "中级"));
        entity.setAvatarEmoji(defaultStr(req.getAvatarEmoji(), "🧑‍💻"));
        entity.setSystemPrompt(req.getSystemPrompt().trim());
        entity.setDimensions(cleanDimensions(req.getDimensions()));
        entity.setMaxRounds(req.getMaxRounds() != null && req.getMaxRounds() > 0 ? req.getMaxRounds() : 10);
        entity.setTtsVoice(defaultStr(req.getTtsVoice(), "zh-CN-YunxiNeural"));
        entity.setTtsRate(defaultStr(req.getTtsRate(), "+0%"));
        interviewerMapper.updateById(entity);
        saveBindings(entity.getId(), req.getBoundFolderIds(), req.getBoundDocIds());
        return toView(entity);
    }

    public InterviewerView duplicate(Long id) {
        InterviewerView source = getView(id);
        Interviewer copy = Interviewer.builder()
                .name(source.getName() + " (副本)")
                .roleTitle(source.getRoleTitle())
                .difficulty(source.getDifficulty())
                .avatarEmoji(source.getAvatarEmoji())
                .systemPrompt(source.getSystemPrompt())
                .dimensions(source.getDimensions())
                .maxRounds(source.getMaxRounds())
                .ttsVoice(source.getTtsVoice())
                .ttsRate(source.getTtsRate())
                .build();
        interviewerMapper.insert(copy);
        saveBindings(copy.getId(), source.getBoundFolderIds(), source.getBoundDocIds());
        return toView(copy);
    }

    public void delete(Long id) {
        relMapper.delete(new LambdaQueryWrapper<InterviewerKnowledgeRel>()
                .eq(InterviewerKnowledgeRel::getInterviewerId, id));
        interviewerMapper.deleteById(id);
    }

    public void saveBindings(Long interviewerId, List<Long> folderIds, List<Long> docIds) {
        relMapper.delete(new LambdaQueryWrapper<InterviewerKnowledgeRel>()
                .eq(InterviewerKnowledgeRel::getInterviewerId, interviewerId));

        if (folderIds != null) {
            for (Long fid : new LinkedHashSet<>(folderIds)) {
                if (fid != null && fid > 0) {
                    relMapper.insert(InterviewerKnowledgeRel.builder()
                            .interviewerId(interviewerId)
                            .targetType("FOLDER")
                            .targetId(fid)
                            .build());
                }
            }
        }
        if (docIds != null) {
            for (Long did : new LinkedHashSet<>(docIds)) {
                if (did != null && did > 0) {
                    relMapper.insert(InterviewerKnowledgeRel.builder()
                            .interviewerId(interviewerId)
                            .targetType("DOC")
                            .targetId(did)
                            .build());
                }
            }
        }
    }

    /**
     * Resolves all READY document IDs bound to an interviewer (expanding bound folders recursively).
     */
    public List<Long> resolveAllowedDocIds(Long interviewerId) {
        List<InterviewerKnowledgeRel> rels = relMapper.selectList(
                new LambdaQueryWrapper<InterviewerKnowledgeRel>()
                        .eq(InterviewerKnowledgeRel::getInterviewerId, interviewerId)
        );
        if (rels.isEmpty()) {
            return List.of();
        }
        Set<Long> docIdSet = new LinkedHashSet<>();
        for (InterviewerKnowledgeRel rel : rels) {
            if ("FOLDER".equals(rel.getTargetType())) {
                docIdSet.addAll(folderService.listDescendantDocIds(rel.getTargetId()));
            } else if ("DOC".equals(rel.getTargetType())) {
                KnowledgeDoc doc = docMapper.selectById(rel.getTargetId());
                if (doc != null && "READY".equals(doc.getStatus())) {
                    docIdSet.add(doc.getId());
                }
            }
        }
        return new ArrayList<>(docIdSet);
    }

    private InterviewerView toView(Interviewer entity) {
        List<InterviewerKnowledgeRel> rels = relMapper.selectList(
                new LambdaQueryWrapper<InterviewerKnowledgeRel>()
                        .eq(InterviewerKnowledgeRel::getInterviewerId, entity.getId())
        );
        List<Long> folderIds = new ArrayList<>();
        List<Long> docIds = new ArrayList<>();
        for (InterviewerKnowledgeRel rel : rels) {
            if ("FOLDER".equals(rel.getTargetType())) {
                folderIds.add(rel.getTargetId());
            } else if ("DOC".equals(rel.getTargetType())) {
                docIds.add(rel.getTargetId());
            }
        }
        int resolvedCount = resolveAllowedDocIds(entity.getId()).size();
        return InterviewerView.builder()
                .id(entity.getId())
                .name(entity.getName())
                .roleTitle(entity.getRoleTitle())
                .difficulty(entity.getDifficulty())
                .avatarEmoji(entity.getAvatarEmoji())
                .systemPrompt(entity.getSystemPrompt())
                .dimensions(entity.getDimensions() != null ? entity.getDimensions() : List.of())
                .maxRounds(entity.getMaxRounds())
                .ttsVoice(entity.getTtsVoice())
                .ttsRate(entity.getTtsRate())
                .boundFolderIds(folderIds)
                .boundDocIds(docIds)
                .resolvedDocCount(resolvedCount)
                .build();
    }

    private void validateRequest(InterviewerSaveRequest req) {
        if (req.getName() == null || req.getName().isBlank()) {
            throw new IllegalArgumentException("面试官名称不能为空");
        }
        if (req.getSystemPrompt() == null || req.getSystemPrompt().isBlank()) {
            throw new IllegalArgumentException("系统提示词不能为空");
        }
    }

    private List<String> cleanDimensions(List<String> dims) {
        if (dims == null) return List.of();
        return dims.stream()
                .filter(Objects::nonNull)
                .map(String::trim)
                .filter(s -> !s.isEmpty())
                .distinct()
                .toList();
    }

    private String defaultStr(String val, String fallback) {
        return (val == null || val.isBlank()) ? fallback : val.trim();
    }
}
