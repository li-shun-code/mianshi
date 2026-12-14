package com.mianshi.resume;

import com.baomidou.mybatisplus.core.conditions.query.LambdaQueryWrapper;
import com.fasterxml.jackson.core.type.TypeReference;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.mianshi.entity.ResumeDoc;
import com.mianshi.entity.ResumeOptimizationLog;
import com.mianshi.entity.ResumeVersion;
import com.mianshi.llm.LlmClient;
import com.mianshi.llm.LlmMessage;
import com.mianshi.llm.LlmResponse;
import com.mianshi.mapper.ResumeDocMapper;
import com.mianshi.mapper.ResumeOptimizationLogMapper;
import com.mianshi.mapper.ResumeVersionMapper;
import com.mianshi.rag.DocumentParser;
import lombok.AllArgsConstructor;
import lombok.Builder;
import lombok.Data;
import lombok.NoArgsConstructor;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

import java.nio.file.Path;
import java.util.*;

@Slf4j
@Service
@RequiredArgsConstructor
public class ResumeService {

    private final ResumeDocMapper resumeDocMapper;
    private final ResumeVersionMapper resumeVersionMapper;
    private final ResumeOptimizationLogMapper optimizationLogMapper;
    private final LlmClient llmClient;
    private final DocumentParser documentParser;
    private final ObjectMapper objectMapper;

    public static final List<Map<String, String>> TEMPLATES = List.of(
            Map.of("code", "modern-minimal", "name", "现代极简", "desc", "清爽单栏、留白优雅，适合绝大多数互联网岗位"),
            Map.of("code", "executive-two-col", "name", "商务双栏", "desc", "左侧信息栏 + 右侧核心经历，信息密度高"),
            Map.of("code", "tech-dev", "name", "技术极客", "desc", "技能标签化 + 左侧强调色条，突出技术栈与项目"),
            Map.of("code", "classic-clean", "name", "经典清爽", "desc", "居中抬头 + 经典横线分隔，稳重专业，适配金融/国企/学术")
    );

    public List<ResumeDoc> listByUser(Long userId) {
        return resumeDocMapper.selectList(
                new LambdaQueryWrapper<ResumeDoc>()
                        .eq(ResumeDoc::getUserId, userId)
                        .orderByDesc(ResumeDoc::getUpdatedAt)
                        .orderByDesc(ResumeDoc::getId)
        );
    }

    public ResumeDoc getResume(Long resumeId) {
        return resumeDocMapper.selectById(resumeId);
    }

    public List<ResumeVersion> listVersions(Long resumeId) {
        return resumeVersionMapper.selectList(
                new LambdaQueryWrapper<ResumeVersion>()
                        .eq(ResumeVersion::getResumeId, resumeId)
                        .orderByDesc(ResumeVersion::getVersionNo)
        );
    }

    public ResumeVersion getVersion(Long versionId) {
        return resumeVersionMapper.selectById(versionId);
    }

    public ResumeVersion getCurrentVersion(ResumeDoc doc) {
        if (doc == null) return null;
        if (doc.getCurrentVersionId() != null) {
            ResumeVersion v = resumeVersionMapper.selectById(doc.getCurrentVersionId());
            if (v != null) return v;
        }
        List<ResumeVersion> versions = listVersions(doc.getId());
        return versions.isEmpty() ? null : versions.get(0);
    }

    public ResumeContent parseContent(String contentJson) {
        try {
            if (contentJson == null || contentJson.isBlank()) {
                return ResumeContent.createDefaultSample();
            }
            ResumeContent content = objectMapper.readValue(contentJson, ResumeContent.class);
            content.normalize();
            return content;
        } catch (Exception e) {
            log.warn("Failed to parse resume content JSON, fallback to sample: {}", e.getMessage());
            return ResumeContent.createDefaultSample();
        }
    }

    public String toJson(Object obj) {
        try {
            return objectMapper.writeValueAsString(obj);
        } catch (Exception e) {
            throw new IllegalStateException("JSON 序列化失败: " + e.getMessage(), e);
        }
    }

    @Transactional
    public ResumeDoc createResume(Long userId, String title, String targetRole, String targetJd,
                                  String templateCode, String themeColor, ResumeContent content,
                                  String sourceType, String versionTag, String changeSummary) {
        if (content == null) {
            content = ResumeContent.createDefaultSample();
        }
        content.normalize();
        String safeTemplate = normalizeTemplate(templateCode);
        String safeColor = normalizeColor(themeColor);

        ResumeDoc doc = ResumeDoc.builder()
                .userId(userId)
                .title((title == null || title.isBlank()) ? "未命名简历" : title.trim())
                .targetRole(targetRole == null ? "" : targetRole.trim())
                .targetJd(targetJd == null ? "" : targetJd.trim())
                .templateCode(safeTemplate)
                .themeColor(safeColor)
                .currentVersionNo(1)
                .build();
        resumeDocMapper.insert(doc);

        ResumeVersion v1 = ResumeVersion.builder()
                .resumeId(doc.getId())
                .versionNo(1)
                .versionTag((versionTag == null || versionTag.isBlank()) ? "初始版本" : versionTag.trim())
                .sourceType(sourceType == null ? "MANUAL_SAVE" : sourceType)
                .changeSummary((changeSummary == null || changeSummary.isBlank()) ? "创建初始简历" : changeSummary.trim())
                .templateCode(safeTemplate)
                .themeColor(safeColor)
                .contentJson(toJson(content))
                .build();
        resumeVersionMapper.insert(v1);

        doc.setCurrentVersionId(v1.getId());
        resumeDocMapper.updateById(doc);
        return doc;
    }

    /**
     * 更新当前版本草稿（不产生新版本号）
     */
    @Transactional
    public ResumeVersion updateCurrentDraft(Long resumeId, String title, String targetRole, String targetJd,
                                            String templateCode, String themeColor, ResumeContent content) {
        ResumeDoc doc = requireResume(resumeId);
        content.normalize();
        String safeTemplate = normalizeTemplate(templateCode);
        String safeColor = normalizeColor(themeColor);

        if (title != null && !title.isBlank()) doc.setTitle(title.trim());
        if (targetRole != null) doc.setTargetRole(targetRole.trim());
        if (targetJd != null) doc.setTargetJd(targetJd.trim());
        doc.setTemplateCode(safeTemplate);
        doc.setThemeColor(safeColor);

        ResumeVersion current = getCurrentVersion(doc);
        if (current == null) {
            return createNewVersion(resumeId, content, safeTemplate, safeColor, "MANUAL_SAVE", "v1", "保存草稿");
        }
        current.setTemplateCode(safeTemplate);
        current.setThemeColor(safeColor);
        current.setContentJson(toJson(content));
        resumeVersionMapper.updateById(current);
        resumeDocMapper.updateById(doc);
        return current;
    }

    /**
     * 生成新的不可变版本快照
     */
    @Transactional
    public ResumeVersion createNewVersion(Long resumeId, ResumeContent content,
                                          String templateCode, String themeColor,
                                          String sourceType, String versionTag, String changeSummary) {
        ResumeDoc doc = requireResume(resumeId);
        content.normalize();
        int nextNo = (doc.getCurrentVersionNo() == null ? 0 : doc.getCurrentVersionNo()) + 1;
        String safeTemplate = normalizeTemplate(templateCode != null ? templateCode : doc.getTemplateCode());
        String safeColor = normalizeColor(themeColor != null ? themeColor : doc.getThemeColor());

        ResumeVersion version = ResumeVersion.builder()
                .resumeId(resumeId)
                .versionNo(nextNo)
                .versionTag((versionTag == null || versionTag.isBlank()) ? "v" + nextNo : versionTag.trim())
                .sourceType(sourceType == null ? "MANUAL_SAVE" : sourceType)
                .changeSummary((changeSummary == null || changeSummary.isBlank()) ? "保存新版本" : changeSummary.trim())
                .templateCode(safeTemplate)
                .themeColor(safeColor)
                .contentJson(toJson(content))
                .build();
        resumeVersionMapper.insert(version);

        doc.setCurrentVersionNo(nextNo);
        doc.setCurrentVersionId(version.getId());
        doc.setTemplateCode(safeTemplate);
        doc.setThemeColor(safeColor);
        resumeDocMapper.updateById(doc);
        return version;
    }

    /**
     * 无损回滚：基于目标历史版本创建全新版本 v(N+1)
     */
    @Transactional
    public ResumeVersion rollbackToVersion(Long resumeId, Long targetVersionId) {
        requireResume(resumeId);
        ResumeVersion target = resumeVersionMapper.selectById(targetVersionId);
        if (target == null || !Objects.equals(target.getResumeId(), resumeId)) {
            throw new IllegalArgumentException("目标历史版本不存在");
        }
        ResumeContent content = parseContent(target.getContentJson());
        return createNewVersion(
                resumeId,
                content,
                target.getTemplateCode(),
                target.getThemeColor(),
                "ROLLBACK",
                "回滚至 v" + target.getVersionNo(),
                "无损回滚自 v" + target.getVersionNo() + (target.getVersionTag() != null ? "（" + target.getVersionTag() + "）" : "")
        );
    }

    @Transactional
    public void deleteResume(Long resumeId) {
        resumeVersionMapper.delete(new LambdaQueryWrapper<ResumeVersion>().eq(ResumeVersion::getResumeId, resumeId));
        optimizationLogMapper.delete(new LambdaQueryWrapper<ResumeOptimizationLog>().eq(ResumeOptimizationLog::getResumeId, resumeId));
        resumeDocMapper.deleteById(resumeId);
    }

    /**
     * AI 从零生成结构化简历（严格 STAR 法则）
     */
    @Transactional
    public ResumeDoc generateWithAi(Long userId, String title, String targetRole, String targetJd,
                                    String rawBackground, String templateCode, String themeColor) {
        String systemPrompt = """
                你是一名资深互联网技术招聘专家与简历撰写顾问。请根据用户提供的目标岗位、岗位 JD 和个人背景，使用 STAR 法则（情境、任务、行动、量化结果）撰写一份专业、真实、极具竞争力的结构化中文简历。
                
                【严格要求】
                1. 必须输出纯 JSON，不要包含 Markdown 代码块或其他多余说明。
                2. 严禁编造虚假的手机号码或个人隐私信息；如果用户未提供电话/邮箱，请留空字符串 ""。
                3. 工作亮点和项目亮点必须尽量包含清晰的动作动词与合理量化指标（如果用户背景未提供具体数字，可用贴合场景的保守定性/范围描述，切勿夸张造假）。
                4. 输出 JSON 必须严格匹配以下 schema：
                {
                  "basicInfo": {
                    "name": "姓名或称呼",
                    "title": "求职岗位",
                    "phone": "",
                    "email": "",
                    "location": "城市",
                    "website": "",
                    "yearsOfExp": "如 5年经验"
                  },
                  "summary": "2-3句个人优势总结",
                  "skillGroups": [
                    {"category": "技能分类", "items": ["技能1", "技能2"]}
                  ],
                  "workExperiences": [
                    {"company": "公司名", "role": "职位", "period": "2022.03 - 至今", "location": "城市", "highlights": ["STAR 亮点1", "STAR 亮点2"]}
                  ],
                  "projectExperiences": [
                    {"name": "项目名", "role": "担任角色", "period": "2023.01 - 2023.12", "techStack": "技术栈", "description": "一句话项目背景", "highlights": ["STAR 亮点1", "STAR 亮点2"]}
                  ],
                  "educations": [
                    {"school": "学校", "degree": "学历", "major": "专业", "period": "2016.09 - 2020.06", "honors": "荣誉"}
                  ],
                  "certifications": ["证书或荣誉"]
                }
                """;

        String userPrompt = "【目标岗位】\n" + safeStr(targetRole) + "\n\n"
                + "【目标岗位 JD】\n" + (targetJd == null || targetJd.isBlank() ? "未提供具体 JD，请按行业标准撰写" : targetJd) + "\n\n"
                + "【个人背景与经历草稿】\n" + safeStr(rawBackground);

        LlmResponse response = llmClient.chat(List.of(
                LlmMessage.system(systemPrompt),
                LlmMessage.user(userPrompt)
        ), 0.35, true);

        ResumeContent generated = parseResumeFromLlmJson(response.content());
        String finalTitle = (title == null || title.isBlank())
                ? (safeStr(targetRole).isBlank() ? "AI 生成简历" : targetRole.trim() + " - AI生成")
                : title.trim();

        return createResume(
                userId, finalTitle, targetRole, targetJd,
                templateCode, themeColor, generated,
                "AI_GENERATE", "AI 初稿", "AI 基于目标岗位与个人背景生成"
        );
    }

    /**
     * 从上传文件（PDF/DOCX/MD/TXT）解析并结构化导入简历
     */
    @Transactional
    public ResumeDoc importFromFile(Long userId, Path filePath, String originalFilename,
                                    String targetRole, String targetJd) throws Exception {
        String rawText = documentParser.parseText(filePath);
        if (rawText == null || rawText.isBlank()) {
            throw new IllegalArgumentException("无法从文件中提取有效文本内容");
        }
        String systemPrompt = """
                你是简历结构化解析助手。请将用户提供的原始简历纯文本提取并整理为严格 JSON，完整保留原文事实，不要编造不存在的经历。
                必须输出纯 JSON，字段格式为：
                {
                  "basicInfo": {"name":"","title":"","phone":"","email":"","location":"","website":"","yearsOfExp":""},
                  "summary": "",
                  "skillGroups": [{"category":"","items":[]}],
                  "workExperiences": [{"company":"","role":"","period":"","location":"","highlights":[]}],
                  "projectExperiences": [{"name":"","role":"","period":"","techStack":"","description":"","highlights":[]}],
                  "educations": [{"school":"","degree":"","major":"","period":"","honors":""}],
                  "certifications": []
                }
                """;
        String clipped = rawText.length() > 6000 ? rawText.substring(0, 6000) : rawText;
        LlmResponse response = llmClient.chat(List.of(
                LlmMessage.system(systemPrompt),
                LlmMessage.user("以下是原始简历文本，请解析为结构化 JSON：\n\n" + clipped)
        ), 0.1, true);

        ResumeContent parsed = parseResumeFromLlmJson(response.content());
        String baseName = originalFilename == null ? "导入简历" : originalFilename.replaceAll("\\.[^.]+$", "");
        return createResume(
                userId, baseName, targetRole, targetJd,
                "modern-minimal", "#2563eb", parsed,
                "IMPORT", "导入原始简历", "从文件 " + originalFilename + " 解析导入"
        );
    }

    /**
     * AI 诊断与优化已有简历：输出匹配度评分、缺失关键词、逐条 Diff 改写建议
     */
    @Transactional
    public OptimizationResult optimizeWithAi(Long resumeId, String targetRole, String targetJd) {
        ResumeDoc doc = requireResume(resumeId);
        if (targetRole != null && !targetRole.isBlank()) doc.setTargetRole(targetRole.trim());
        if (targetJd != null && !targetJd.isBlank()) doc.setTargetJd(targetJd.trim());
        resumeDocMapper.updateById(doc);

        ResumeVersion current = getCurrentVersion(doc);
        ResumeContent content = parseContent(current.getContentJson());

        String systemPrompt = """
                你是一名顶级简历优化顾问，擅长对照目标岗位 JD 进行 ATS 关键词诊断和 STAR 法则逐句改写。
                请分析用户当前简历 JSON 和目标岗位 JD，给出诊断报告和具体可落地的逐句修改建议（Diff）。
                
                【严格 JSON 输出格式】
                {
                  "diagnosisScore": 76,
                  "summaryComment": "一段话总体诊断评价",
                  "strengths": ["优势1", "优势2"],
                  "gaps": ["短板1", "短板2"],
                  "missingKeywords": ["关键词1", "关键词2"],
                  "suggestions": [
                    {
                      "id": "sug_1",
                      "section": "summary",
                      "targetIndex": 0,
                      "bulletIndex": 0,
                      "label": "个人简介优化",
                      "reason": "为什么需要这样修改",
                      "before": "修改前原文",
                      "after": "修改后优化文案（使用 STAR 法则和更强动词/量化表达）"
                    }
                  ]
                }
                
                【section 允许取值】
                - "summary": 个人简介（targetIndex=0, bulletIndex=0）
                - "work": 工作经历亮点（targetIndex 为 workExperiences 的 0-based 下标，bulletIndex 为 highlights 的 0-based 下标）
                - "project": 项目经历亮点（targetIndex 为 projectExperiences 的 0-based 下标，bulletIndex 为 highlights 的 0-based 下标）
                
                请给出 3 到 6 条最高价值的修改建议，before 必须忠实于原简历内容，after 必须可直接替换使用。只输出纯 JSON。
                """;

        String userPrompt = "【目标岗位】" + safeStr(doc.getTargetRole()) + "\n"
                + "【目标 JD】\n" + (safeStr(doc.getTargetJd()).isBlank() ? "未提供特定 JD，按该岗位高级标准诊断" : doc.getTargetJd()) + "\n\n"
                + "【当前简历 JSON】\n" + toJson(content);

        LlmResponse response = llmClient.chat(List.of(
                LlmMessage.system(systemPrompt),
                LlmMessage.user(userPrompt)
        ), 0.3, true);

        OptimizationResult result = parseOptimizationFromLlmJson(response.content());

        ResumeOptimizationLog logEntity = ResumeOptimizationLog.builder()
                .resumeId(resumeId)
                .versionId(current.getId())
                .diagnosisScore(result.getDiagnosisScore())
                .diagnosisJson(toJson(Map.of(
                        "summaryComment", safeStr(result.getSummaryComment()),
                        "strengths", result.getStrengths(),
                        "gaps", result.getGaps(),
                        "missingKeywords", result.getMissingKeywords()
                )))
                .diffSuggestionsJson(toJson(result.getSuggestions()))
                .build();
        optimizationLogMapper.insert(logEntity);
        result.setLogId(logEntity.getId());
        return result;
    }

    /**
     * 应用用户勾选的 AI 优化建议，并自动生成新的不可变版本快照
     */
    @Transactional
    public ResumeVersion applySuggestions(Long resumeId, Long logId, List<String> selectedIds, String versionTag) {
        ResumeDoc doc = requireResume(resumeId);
        ResumeOptimizationLog optLog = optimizationLogMapper.selectById(logId);
        if (optLog == null || !Objects.equals(optLog.getResumeId(), resumeId)) {
            throw new IllegalArgumentException("优化日志不存在");
        }
        ResumeVersion current = getCurrentVersion(doc);
        ResumeContent content = parseContent(current.getContentJson());

        List<DiffSuggestion> suggestions;
        try {
            suggestions = objectMapper.readValue(optLog.getDiffSuggestionsJson(), new TypeReference<>() {});
        } catch (Exception e) {
            throw new IllegalStateException("解析优化建议失败", e);
        }

        Set<String> idSet = selectedIds == null ? Set.of() : new HashSet<>(selectedIds);
        int applied = 0;
        for (DiffSuggestion s : suggestions) {
            if (!idSet.isEmpty() && !idSet.contains(s.getId())) continue;
            if (s.getAfter() == null || s.getAfter().isBlank()) continue;

            if ("summary".equalsIgnoreCase(s.getSection())) {
                content.setSummary(s.getAfter().trim());
                applied++;
            } else if ("work".equalsIgnoreCase(s.getSection())) {
                if (s.getTargetIndex() >= 0 && s.getTargetIndex() < content.getWorkExperiences().size()) {
                    List<String> hl = content.getWorkExperiences().get(s.getTargetIndex()).getHighlights();
                    if (s.getBulletIndex() >= 0 && s.getBulletIndex() < hl.size()) {
                        hl.set(s.getBulletIndex(), s.getAfter().trim());
                    } else {
                        hl.add(s.getAfter().trim());
                    }
                    applied++;
                }
            } else if ("project".equalsIgnoreCase(s.getSection())) {
                if (s.getTargetIndex() >= 0 && s.getTargetIndex() < content.getProjectExperiences().size()) {
                    List<String> hl = content.getProjectExperiences().get(s.getTargetIndex()).getHighlights();
                    if (s.getBulletIndex() >= 0 && s.getBulletIndex() < hl.size()) {
                        hl.set(s.getBulletIndex(), s.getAfter().trim());
                    } else {
                        hl.add(s.getAfter().trim());
                    }
                    applied++;
                }
            }
        }

        String tag = (versionTag == null || versionTag.isBlank()) ? "AI 优化版" : versionTag.trim();
        return createNewVersion(
                resumeId, content, doc.getTemplateCode(), doc.getThemeColor(),
                "AI_OPTIMIZE", tag, "应用了 " + applied + " 条 AI 优化建议"
        );
    }

    /**
     * 对比任意两个版本快照的结构化差异
     */
    public VersionDiffResult diffVersions(Long resumeId, Long v1Id, Long v2Id) {
        ResumeVersion v1 = resumeVersionMapper.selectById(v1Id);
        ResumeVersion v2 = resumeVersionMapper.selectById(v2Id);
        if (v1 == null || v2 == null
                || !Objects.equals(v1.getResumeId(), resumeId)
                || !Objects.equals(v2.getResumeId(), resumeId)) {
            throw new IllegalArgumentException("版本不存在或不属于当前简历");
        }
        ResumeContent c1 = parseContent(v1.getContentJson());
        ResumeContent c2 = parseContent(v2.getContentJson());

        List<VersionDiffItem> items = new ArrayList<>();

        compareField(items, "模板与主题",
                v1.getTemplateCode() + " / " + v1.getThemeColor(),
                v2.getTemplateCode() + " / " + v2.getThemeColor());
        compareField(items, "基本信息",
                formatBasic(c1.getBasicInfo()),
                formatBasic(c2.getBasicInfo()));
        compareField(items, "个人简介", c1.getSummary(), c2.getSummary());
        compareField(items, "专业技能", formatSkills(c1.getSkillGroups()), formatSkills(c2.getSkillGroups()));
        compareField(items, "工作经历", formatWorks(c1.getWorkExperiences()), formatWorks(c2.getWorkExperiences()));
        compareField(items, "项目经历", formatProjects(c1.getProjectExperiences()), formatProjects(c2.getProjectExperiences()));
        compareField(items, "教育背景", formatEducations(c1.getEducations()), formatEducations(c2.getEducations()));
        compareField(items, "证书与荣誉", String.join("、", c1.getCertifications()), String.join("、", c2.getCertifications()));

        return VersionDiffResult.builder()
                .leftVersionNo(v1.getVersionNo())
                .leftVersionTag(v1.getVersionTag())
                .rightVersionNo(v2.getVersionNo())
                .rightVersionTag(v2.getVersionTag())
                .changedCount((int) items.stream().filter(VersionDiffItem::isChanged).count())
                .items(items)
                .build();
    }

    public List<ResumeOptimizationLog> listOptimizationLogs(Long resumeId) {
        return optimizationLogMapper.selectList(
                new LambdaQueryWrapper<ResumeOptimizationLog>()
                        .eq(ResumeOptimizationLog::getResumeId, resumeId)
                        .orderByDesc(ResumeOptimizationLog::getId)
        );
    }

    private void compareField(List<VersionDiffItem> items, String section, String left, String right) {
        String l = left == null ? "" : left.trim();
        String r = right == null ? "" : right.trim();
        items.add(VersionDiffItem.builder()
                .section(section)
                .before(l)
                .after(r)
                .changed(!l.equals(r))
                .build());
    }

    private String formatBasic(ResumeContent.BasicInfo b) {
        if (b == null) return "";
        return String.join(" | ", List.of(
                safeStr(b.getName()), safeStr(b.getTitle()), safeStr(b.getYearsOfExp()),
                safeStr(b.getLocation()), safeStr(b.getPhone()), safeStr(b.getEmail()), safeStr(b.getWebsite())
        ).stream().filter(s -> !s.isBlank()).toList());
    }

    private String formatSkills(List<ResumeContent.SkillGroup> list) {
        StringBuilder sb = new StringBuilder();
        for (ResumeContent.SkillGroup sg : list) {
            sb.append(sg.getCategory()).append(": ").append(String.join(", ", sg.getItems())).append("\n");
        }
        return sb.toString().trim();
    }

    private String formatWorks(List<ResumeContent.WorkExperience> list) {
        StringBuilder sb = new StringBuilder();
        for (ResumeContent.WorkExperience w : list) {
            sb.append(w.getCompany()).append(" | ").append(w.getRole()).append(" | ").append(w.getPeriod()).append("\n");
            for (String h : w.getHighlights()) sb.append("- ").append(h).append("\n");
        }
        return sb.toString().trim();
    }

    private String formatProjects(List<ResumeContent.ProjectExperience> list) {
        StringBuilder sb = new StringBuilder();
        for (ResumeContent.ProjectExperience p : list) {
            sb.append(p.getName()).append(" | ").append(p.getRole()).append(" | ").append(p.getPeriod()).append("\n");
            if (!safeStr(p.getDescription()).isBlank()) sb.append("简介: ").append(p.getDescription()).append("\n");
            for (String h : p.getHighlights()) sb.append("- ").append(h).append("\n");
        }
        return sb.toString().trim();
    }

    private String formatEducations(List<ResumeContent.Education> list) {
        StringBuilder sb = new StringBuilder();
        for (ResumeContent.Education e : list) {
            sb.append(e.getSchool()).append(" | ").append(e.getMajor()).append(" | ").append(e.getDegree())
                    .append(" | ").append(e.getPeriod()).append("\n");
        }
        return sb.toString().trim();
    }

    private ResumeContent parseResumeFromLlmJson(String raw) {
        String cleaned = extractJsonObject(raw);
        try {
            ResumeContent content = objectMapper.readValue(cleaned, ResumeContent.class);
            content.normalize();
            return content;
        } catch (Exception e) {
            log.error("Failed to parse LLM resume JSON: {}", cleaned, e);
            throw new IllegalStateException("AI 返回的简历结构解析失败，请重试");
        }
    }

    private OptimizationResult parseOptimizationFromLlmJson(String raw) {
        String cleaned = extractJsonObject(raw);
        try {
            JsonNode root = objectMapper.readTree(cleaned);
            int score = root.path("diagnosisScore").asInt(75);
            String comment = root.path("summaryComment").asText("整体结构清晰，建议进一步量化成果并与 JD 关键词对齐。");
            List<String> strengths = readStringList(root.path("strengths"));
            List<String> gaps = readStringList(root.path("gaps"));
            List<String> missing = readStringList(root.path("missingKeywords"));
            List<DiffSuggestion> suggestions = new ArrayList<>();
            if (root.path("suggestions").isArray()) {
                int idx = 1;
                for (JsonNode n : root.path("suggestions")) {
                    suggestions.add(DiffSuggestion.builder()
                            .id(n.path("id").asText("sug_" + idx++))
                            .section(n.path("section").asText("summary"))
                            .targetIndex(n.path("targetIndex").asInt(0))
                            .bulletIndex(n.path("bulletIndex").asInt(0))
                            .label(n.path("label").asText("内容优化"))
                            .reason(n.path("reason").asText(""))
                            .before(n.path("before").asText(""))
                            .after(n.path("after").asText(""))
                            .build());
                }
            }
            return OptimizationResult.builder()
                    .diagnosisScore(Math.max(0, Math.min(100, score)))
                    .summaryComment(comment)
                    .strengths(strengths)
                    .gaps(gaps)
                    .missingKeywords(missing)
                    .suggestions(suggestions)
                    .build();
        } catch (Exception e) {
            log.error("Failed to parse LLM optimization JSON: {}", cleaned, e);
            throw new IllegalStateException("AI 诊断结果解析失败，请重试");
        }
    }

    private List<String> readStringList(JsonNode node) {
        List<String> list = new ArrayList<>();
        if (node != null && node.isArray()) {
            for (JsonNode n : node) {
                String v = n.asText("").trim();
                if (!v.isEmpty()) list.add(v);
            }
        }
        return list;
    }

    private String extractJsonObject(String raw) {
        if (raw == null) return "{}";
        String trimmed = raw.trim();
        if (trimmed.startsWith("```")) {
            int firstNewline = trimmed.indexOf('\n');
            int lastFence = trimmed.lastIndexOf("```");
            if (firstNewline > 0 && lastFence > firstNewline) {
                trimmed = trimmed.substring(firstNewline + 1, lastFence).trim();
            }
        }
        int start = trimmed.indexOf('{');
        int end = trimmed.lastIndexOf('}');
        if (start >= 0 && end > start) {
            return trimmed.substring(start, end + 1);
        }
        return trimmed;
    }

    private ResumeDoc requireResume(Long resumeId) {
        ResumeDoc doc = resumeDocMapper.selectById(resumeId);
        if (doc == null) {
            throw new IllegalArgumentException("简历不存在: " + resumeId);
        }
        return doc;
    }

    private String normalizeTemplate(String templateCode) {
        if (templateCode == null) return "modern-minimal";
        return switch (templateCode) {
            case "modern-minimal", "executive-two-col", "tech-dev", "classic-clean" -> templateCode;
            default -> "modern-minimal";
        };
    }

    private String normalizeColor(String themeColor) {
        if (themeColor != null && themeColor.matches("^#[0-9a-fA-F]{6}$")) {
            return themeColor;
        }
        return "#2563eb";
    }

    private String safeStr(String s) {
        return s == null ? "" : s.trim();
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    public static class OptimizationResult {
        private Long logId;
        private int diagnosisScore;
        private String summaryComment;
        @Builder.Default private List<String> strengths = new ArrayList<>();
        @Builder.Default private List<String> gaps = new ArrayList<>();
        @Builder.Default private List<String> missingKeywords = new ArrayList<>();
        @Builder.Default private List<DiffSuggestion> suggestions = new ArrayList<>();
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    public static class DiffSuggestion {
        private String id;
        private String section;
        private int targetIndex;
        private int bulletIndex;
        private String label;
        private String reason;
        private String before;
        private String after;
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    public static class VersionDiffResult {
        private int leftVersionNo;
        private String leftVersionTag;
        private int rightVersionNo;
        private String rightVersionTag;
        private int changedCount;
        private List<VersionDiffItem> items;
    }

    @Data
    @Builder
    @NoArgsConstructor
    @AllArgsConstructor
    public static class VersionDiffItem {
        private String section;
        private String before;
        private String after;
        private boolean changed;
    }
}
