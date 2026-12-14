package com.mianshi;

import com.mianshi.entity.ResumeDoc;
import com.mianshi.entity.ResumeVersion;
import com.mianshi.resume.ResumeContent;
import com.mianshi.resume.ResumeExportService;
import com.mianshi.resume.ResumeService;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.context.SpringBootTest;

import java.nio.charset.StandardCharsets;
import java.util.List;

import static org.assertj.core.api.Assertions.assertThat;

@SpringBootTest
class Phase5ResumeRealTest {

    @Autowired
    private ResumeService resumeService;

    @Autowired
    private ResumeExportService exportService;

    @Test
    void testRealAiGenerateOptimizeVersionDiffRollbackAndAllExports() {
        Long resumeId = null;
        try {
            // 1. 真实 LLM 从零生成结构化 STAR 简历 (v1)
            ResumeDoc doc = resumeService.generateWithAi(
                    1L,
                    "Java架构师实测简历",
                    "高级 Java 后端开发工程师",
                    "负责核心交易与高并发链路架构设计，要求精通 Java 21、Spring Boot、Redis Cluster、Kafka、MySQL 调优，具备高并发秒杀与分布式事务落地经验。",
                    "我叫陈星河，计算机本科毕业5年，在星云互联做过3年订单和支付后端，用 Java、Spring Boot、Redis 和 Kafka 做过双11秒杀系统，把接口耗时从300ms降到了50ms，还做过对账系统。",
                    "modern-minimal",
                    "#2563eb"
            );
            resumeId = doc.getId();
            assertThat(doc.getId()).isNotNull();
            assertThat(doc.getCurrentVersionNo()).isEqualTo(1);

            ResumeVersion v1 = resumeService.getCurrentVersion(doc);
            assertThat(v1).isNotNull();
            assertThat(v1.getSourceType()).isEqualTo("AI_GENERATE");

            ResumeContent c1 = resumeService.parseContent(v1.getContentJson());
            assertThat(c1.getBasicInfo().getName()).isNotBlank();
            assertThat(c1.getSummary()).isNotBlank();
            assertThat(c1.getWorkExperiences().size() + c1.getProjectExperiences().size()).isGreaterThanOrEqualTo(1);
            System.out.println("[Phase5] AI 生成 v1 成功，候选人=" + c1.getBasicInfo().getName()
                    + "，技能分组=" + c1.getSkillGroups().size()
                    + "，工作经历=" + c1.getWorkExperiences().size()
                    + "，项目经历=" + c1.getProjectExperiences().size());

            // 2. 真实 LLM 诊断与逐句 Diff 优化
            ResumeService.OptimizationResult opt = resumeService.optimizeWithAi(
                    resumeId,
                    "高级 Java 后端架构师",
                    "要求具备 JVM 性能调优、分布式锁与防超卖、多级缓存一致性、全链路压测与高可用容灾经验。"
            );
            assertThat(opt.getLogId()).isNotNull();
            assertThat(opt.getDiagnosisScore()).isBetween(0, 100);
            assertThat(opt.getSuggestions()).isNotEmpty();
            System.out.println("[Phase5] AI 诊断完成，匹配分=" + opt.getDiagnosisScore()
                    + "，缺失关键词=" + opt.getMissingKeywords()
                    + "，建议条数=" + opt.getSuggestions().size());

            // 3. 应用全部 AI 建议，自动生成 v2 不可变快照
            List<String> allIds = opt.getSuggestions().stream()
                    .map(ResumeService.DiffSuggestion::getId)
                    .toList();
            ResumeVersion v2 = resumeService.applySuggestions(resumeId, opt.getLogId(), allIds, "AI 深度优化版");
            assertThat(v2.getVersionNo()).isEqualTo(2);
            assertThat(v2.getSourceType()).isEqualTo("AI_OPTIMIZE");

            // 4. 任意两版本结构化 Diff 对比 (v1 vs v2)
            ResumeService.VersionDiffResult diff = resumeService.diffVersions(resumeId, v1.getId(), v2.getId());
            assertThat(diff.getLeftVersionNo()).isEqualTo(1);
            assertThat(diff.getRightVersionNo()).isEqualTo(2);
            assertThat(diff.getChangedCount()).isGreaterThanOrEqualTo(1);
            System.out.println("[Phase5] 版本 Diff(v1 vs v2) 检出变更模块数=" + diff.getChangedCount());

            // 5. 无损回滚至 v1，生成 v3 快照且保留历史不丢失
            ResumeVersion v3 = resumeService.rollbackToVersion(resumeId, v1.getId());
            assertThat(v3.getVersionNo()).isEqualTo(3);
            assertThat(v3.getSourceType()).isEqualTo("ROLLBACK");
            assertThat(v3.getContentJson()).isEqualTo(v1.getContentJson());
            assertThat(resumeService.listVersions(resumeId)).hasSize(3);
            System.out.println("[Phase5] 无损回滚成功，生成 v3，历史版本总数=3");

            // 6. 验证 4 套模板渲染 + 4 种格式导出 (PDF / DOCX / Markdown / HTML)
            ResumeDoc latestDoc = resumeService.getResume(resumeId);
            for (String tpl : List.of("modern-minimal", "executive-two-col", "tech-dev", "classic-clean")) {
                v2.setTemplateCode(tpl);
                String html = exportService.exportHtml(latestDoc, v2);
                assertThat(html).contains("<!DOCTYPE html");
                assertThat(html).contains(c1.getBasicInfo().getName());
            }

            v2.setTemplateCode("executive-two-col");
            byte[] pdfBytes = exportService.exportPdf(latestDoc, v2);
            assertThat(pdfBytes.length).isGreaterThan(5000);
            assertThat(new String(pdfBytes, 0, 5, StandardCharsets.US_ASCII)).isEqualTo("%PDF-");

            byte[] docxBytes = exportService.exportDocx(latestDoc, v2);
            assertThat(docxBytes.length).isGreaterThan(2000);
            assertThat(docxBytes[0]).isEqualTo((byte) 'P');
            assertThat(docxBytes[1]).isEqualTo((byte) 'K');

            byte[] mdBytes = exportService.exportMarkdown(latestDoc, v2);
            String md = new String(mdBytes, StandardCharsets.UTF_8);
            assertThat(md).contains("# ").contains("## ");

            String htmlOut = exportService.exportHtml(latestDoc, v2);
            assertThat(htmlOut).contains("<!DOCTYPE html").contains("工作经历");

            System.out.println("[Phase5] 4 种格式导出全部通过: PDF=" + pdfBytes.length + "B, DOCX="
                    + docxBytes.length + "B, MD=" + mdBytes.length + "B, HTML=" + htmlOut.length() + " chars");
        } finally {
            if (resumeId != null) {
                resumeService.deleteResume(resumeId);
            }
        }
    }
}
