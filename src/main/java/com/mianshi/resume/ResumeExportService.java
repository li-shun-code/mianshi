package com.mianshi.resume;

import com.mianshi.entity.ResumeDoc;
import com.mianshi.entity.ResumeVersion;
import com.openhtmltopdf.pdfboxout.PdfRendererBuilder;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.apache.poi.xwpf.usermodel.*;
import org.openxmlformats.schemas.wordprocessingml.x2006.main.*;
import org.springframework.stereotype.Service;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * 简历多格式导出引擎：4 套出版级高颜值 A4 HTML 模板、PDF（OpenHTMLtoPDF）、Word（Apache POI DOCX）与 Markdown
 */
@Slf4j
@Service
@RequiredArgsConstructor
public class ResumeExportService {

    private final ResumeService resumeService;

    private static final List<String> CJK_FONT_CANDIDATES = List.of(
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/Library/Fonts/Arial Unicode.ttf",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.otf",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "C:\\Windows\\Fonts\\msyh.ttf",
            "C:\\Windows\\Fonts\\simhei.ttf"
    );

    public String exportHtml(ResumeDoc doc, ResumeVersion version) {
        ResumeContent content = resumeService.parseContent(version.getContentJson());
        String template = version.getTemplateCode() != null ? version.getTemplateCode() : doc.getTemplateCode();
        String color = version.getThemeColor() != null ? version.getThemeColor() : doc.getThemeColor();
        return renderXhtml(doc.getTitle(), content, template, color);
    }

    public byte[] exportPdf(ResumeDoc doc, ResumeVersion version) {
        String xhtml = exportHtml(doc, version);
        try (ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            PdfRendererBuilder builder = new PdfRendererBuilder();
            builder.useFastMode();
            File cjkFont = detectCjkFont();
            if (cjkFont != null) {
                builder.useFont(cjkFont, "ResumeCJK");
            } else {
                log.warn("No CJK TTF font found on host; PDF Chinese glyphs may fall back.");
            }
            builder.withHtmlContent(xhtml, null);
            builder.toStream(out);
            builder.run();
            return out.toByteArray();
        } catch (Exception e) {
            log.error("PDF export failed for resume {}", doc.getId(), e);
            throw new IllegalStateException("PDF 导出失败: " + e.getMessage(), e);
        }
    }

    public byte[] exportDocx(ResumeDoc doc, ResumeVersion version) {
        ResumeContent content = resumeService.parseContent(version.getContentJson());
        String hexColor = cleanHex(version.getThemeColor() != null ? version.getThemeColor() : doc.getThemeColor());

        try (XWPFDocument word = new XWPFDocument(); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            // 设置更优雅的 A4 窄页边距
            CTSectPr sectPr = word.getDocument().getBody().addNewSectPr();
            CTPageMar pageMar = sectPr.addNewPgMar();
            pageMar.setTop(BigInteger.valueOf(850));
            pageMar.setBottom(BigInteger.valueOf(850));
            pageMar.setLeft(BigInteger.valueOf(950));
            pageMar.setRight(BigInteger.valueOf(950));

            XWPFParagraph nameP = word.createParagraph();
            nameP.setSpacingAfter(60);
            XWPFRun nameRun = nameP.createRun();
            nameRun.setText(safe(content.getBasicInfo().getName(), doc.getTitle()));
            nameRun.setBold(true);
            nameRun.setFontSize(22);
            nameRun.setColor(hexColor);
            nameRun.setFontFamily("Microsoft YaHei");

            if (!isBlank(content.getBasicInfo().getTitle())) {
                XWPFRun titleRun = nameP.createRun();
                titleRun.setText("    " + content.getBasicInfo().getTitle());
                titleRun.setFontSize(12);
                titleRun.setColor("475569");
                titleRun.setFontFamily("Microsoft YaHei");
            }

            List<String> contacts = buildContactList(content.getBasicInfo());
            if (!contacts.isEmpty()) {
                XWPFParagraph cp = word.createParagraph();
                cp.setSpacingAfter(180);
                XWPFRun cr = cp.createRun();
                cr.setText(String.join("   •   ", contacts));
                cr.setFontSize(9);
                cr.setColor("64748B");
                cr.setFontFamily("Microsoft YaHei");
            }

            if (!isBlank(content.getSummary())) {
                addDocxSectionTitle(word, "个人简介", hexColor);
                XWPFParagraph p = word.createParagraph();
                p.setSpacingAfter(140);
                p.setIndentationLeft(120);
                XWPFRun r = p.createRun();
                r.setText(content.getSummary());
                r.setFontSize(10);
                r.setColor("1E293B");
                r.setFontFamily("Microsoft YaHei");
            }

            if (!content.getSkillGroups().isEmpty()) {
                addDocxSectionTitle(word, "专业技能", hexColor);
                for (ResumeContent.SkillGroup sg : content.getSkillGroups()) {
                    XWPFParagraph p = word.createParagraph();
                    p.setSpacingAfter(60);
                    XWPFRun cat = p.createRun();
                    cat.setText(safe(sg.getCategory(), "技能") + "：");
                    cat.setBold(true);
                    cat.setFontSize(10);
                    cat.setColor("0F172A");
                    cat.setFontFamily("Microsoft YaHei");
                    XWPFRun items = p.createRun();
                    items.setText(String.join("  /  ", sg.getItems()));
                    items.setFontSize(10);
                    items.setColor("334155");
                    items.setFontFamily("Microsoft YaHei");
                }
            }

            if (!content.getWorkExperiences().isEmpty()) {
                addDocxSectionTitle(word, "工作经历", hexColor);
                for (ResumeContent.WorkExperience w : content.getWorkExperiences()) {
                    XWPFParagraph hp = word.createParagraph();
                    hp.setSpacingBefore(90);
                    hp.setSpacingAfter(40);
                    XWPFRun comp = hp.createRun();
                    comp.setText(safe(w.getCompany(), ""));
                    comp.setBold(true);
                    comp.setFontSize(11);
                    comp.setColor("0F172A");
                    comp.setFontFamily("Microsoft YaHei");
                    XWPFRun meta = hp.createRun();
                    meta.setText("   ·   " + safe(w.getRole(), "") + "   （" + safe(w.getPeriod(), "") + "）");
                    meta.setFontSize(10);
                    meta.setColor("475569");
                    meta.setFontFamily("Microsoft YaHei");

                    for (String hl : w.getHighlights()) {
                        addDocxBullet(word, hl, hexColor);
                    }
                }
            }

            if (!content.getProjectExperiences().isEmpty()) {
                addDocxSectionTitle(word, "项目经历", hexColor);
                for (ResumeContent.ProjectExperience proj : content.getProjectExperiences()) {
                    XWPFParagraph hp = word.createParagraph();
                    hp.setSpacingBefore(90);
                    hp.setSpacingAfter(40);
                    XWPFRun pn = hp.createRun();
                    pn.setText(safe(proj.getName(), ""));
                    pn.setBold(true);
                    pn.setFontSize(11);
                    pn.setColor("0F172A");
                    pn.setFontFamily("Microsoft YaHei");
                    XWPFRun pm = hp.createRun();
                    pm.setText("   ·   " + safe(proj.getRole(), "") + "   （" + safe(proj.getPeriod(), "") + "）");
                    pm.setFontSize(10);
                    pm.setColor("475569");
                    pm.setFontFamily("Microsoft YaHei");

                    if (!isBlank(proj.getTechStack())) {
                        XWPFParagraph tp = word.createParagraph();
                        tp.setSpacingAfter(40);
                        XWPFRun tr = tp.createRun();
                        tr.setText("技术栈：" + proj.getTechStack());
                        tr.setBold(true);
                        tr.setFontSize(9);
                        tr.setColor(hexColor);
                        tr.setFontFamily("Microsoft YaHei");
                    }
                    if (!isBlank(proj.getDescription())) {
                        XWPFParagraph dp = word.createParagraph();
                        dp.setSpacingAfter(40);
                        XWPFRun dr = dp.createRun();
                        dr.setText(proj.getDescription());
                        dr.setFontSize(9.5);
                        dr.setColor("475569");
                        dr.setFontFamily("Microsoft YaHei");
                    }
                    for (String hl : proj.getHighlights()) {
                        addDocxBullet(word, hl, hexColor);
                    }
                }
            }

            if (!content.getEducations().isEmpty()) {
                addDocxSectionTitle(word, "教育背景", hexColor);
                for (ResumeContent.Education ed : content.getEducations()) {
                    XWPFParagraph p = word.createParagraph();
                    p.setSpacingAfter(60);
                    XWPFRun r1 = p.createRun();
                    r1.setText(safe(ed.getSchool(), "") + "  ·  " + safe(ed.getMajor(), "") + "（" + safe(ed.getDegree(), "") + "）");
                    r1.setBold(true);
                    r1.setFontSize(10);
                    r1.setColor("0F172A");
                    r1.setFontFamily("Microsoft YaHei");
                    XWPFRun r2 = p.createRun();
                    r2.setText("   " + safe(ed.getPeriod(), "") + (isBlank(ed.getHonors()) ? "" : "  |  " + ed.getHonors()));
                    r2.setFontSize(9);
                    r2.setColor("475569");
                    r2.setFontFamily("Microsoft YaHei");
                }
            }

            if (!content.getCertifications().isEmpty()) {
                addDocxSectionTitle(word, "证书与荣誉", hexColor);
                for (String c : content.getCertifications()) {
                    addDocxBullet(word, c, hexColor);
                }
            }

            word.write(out);
            return out.toByteArray();
        } catch (Exception e) {
            log.error("DOCX export failed for resume {}", doc.getId(), e);
            throw new IllegalStateException("Word 导出失败: " + e.getMessage(), e);
        }
    }

    public byte[] exportMarkdown(ResumeDoc doc, ResumeVersion version) {
        ResumeContent c = resumeService.parseContent(version.getContentJson());
        StringBuilder md = new StringBuilder();
        md.append("# ").append(safe(c.getBasicInfo().getName(), doc.getTitle()));
        if (!isBlank(c.getBasicInfo().getTitle())) {
            md.append(" — ").append(c.getBasicInfo().getTitle());
        }
        md.append("\n\n");
        List<String> contacts = buildContactList(c.getBasicInfo());
        if (!contacts.isEmpty()) {
            md.append("> ").append(String.join(" | ", contacts)).append("\n\n");
        }
        if (!isBlank(c.getSummary())) {
            md.append("## 个人简介\n\n").append(c.getSummary()).append("\n\n");
        }
        if (!c.getSkillGroups().isEmpty()) {
            md.append("## 专业技能\n\n");
            for (ResumeContent.SkillGroup sg : c.getSkillGroups()) {
                md.append("- **").append(safe(sg.getCategory(), "技能")).append("**：")
                        .append(String.join(" / ", sg.getItems())).append("\n");
            }
            md.append("\n");
        }
        if (!c.getWorkExperiences().isEmpty()) {
            md.append("## 工作经历\n\n");
            for (ResumeContent.WorkExperience w : c.getWorkExperiences()) {
                md.append("### ").append(safe(w.getCompany(), "")).append(" · ").append(safe(w.getRole(), ""))
                        .append("（").append(safe(w.getPeriod(), "")).append("）\n\n");
                for (String h : w.getHighlights()) {
                    md.append("- ").append(h).append("\n");
                }
                md.append("\n");
            }
        }
        if (!c.getProjectExperiences().isEmpty()) {
            md.append("## 项目经历\n\n");
            for (ResumeContent.ProjectExperience p : c.getProjectExperiences()) {
                md.append("### ").append(safe(p.getName(), "")).append(" · ").append(safe(p.getRole(), ""))
                        .append("（").append(safe(p.getPeriod(), "")).append("）\n\n");
                if (!isBlank(p.getTechStack())) {
                    md.append("**技术栈**：`").append(p.getTechStack()).append("`\n\n");
                }
                if (!isBlank(p.getDescription())) {
                    md.append(p.getDescription()).append("\n\n");
                }
                for (String h : p.getHighlights()) {
                    md.append("- ").append(h).append("\n");
                }
                md.append("\n");
            }
        }
        if (!c.getEducations().isEmpty()) {
            md.append("## 教育背景\n\n");
            for (ResumeContent.Education e : c.getEducations()) {
                md.append("- **").append(safe(e.getSchool(), "")).append("** | ")
                        .append(safe(e.getMajor(), "")).append("（").append(safe(e.getDegree(), "")).append("） | ")
                        .append(safe(e.getPeriod(), ""));
                if (!isBlank(e.getHonors())) md.append(" | ").append(e.getHonors());
                md.append("\n");
            }
            md.append("\n");
        }
        if (!c.getCertifications().isEmpty()) {
            md.append("## 证书与荣誉\n\n");
            for (String cert : c.getCertifications()) {
                md.append("- ").append(cert).append("\n");
            }
        }
        return md.toString().getBytes(StandardCharsets.UTF_8);
    }

    /**
     * 渲染严格 XHTML（高颜值出版级排版，100% 兼容浏览器 A4 预览与 OpenHTMLtoPDF 渲染）
     */
    public String renderXhtml(String docTitle, ResumeContent c, String templateCode, String themeColor) {
        c.normalize();
        String color = (themeColor != null && themeColor.matches("^#[0-9a-fA-F]{6}$")) ? themeColor : "#2563eb";
        String softBg = tintHex(color, 0.93);
        String softBorder = tintHex(color, 0.78);
        String darkAccent = shadeHex(color, 0.25);
        String tpl = templateCode == null ? "modern-minimal" : templateCode;

        boolean fullBleed = "executive-two-col".equals(tpl) || "tech-dev".equals(tpl);
        String pageMargin = fullBleed ? "0mm" : "12mm 15mm";

        String body = switch (tpl) {
            case "executive-two-col" -> renderExecutiveTwoColBody(c, color, softBg, softBorder, darkAccent);
            case "tech-dev" -> renderTechDevBody(c, color, softBg, softBorder);
            case "classic-clean" -> renderClassicCleanBody(c, color, softBg);
            default -> renderModernMinimalBody(c, color, softBg, softBorder);
        };

        return "<!DOCTYPE html PUBLIC \"-//W3C//DTD XHTML 1.0 Strict//EN\" \"http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd\">\n"
                + "<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"zh-CN\">\n"
                + "<head>\n"
                + "<meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\" />\n"
                + "<title>" + esc(safe(docTitle, "个人简历")) + "</title>\n"
                + "<style type=\"text/css\">\n"
                + "@page { size: A4; margin: " + pageMargin + "; }\n"
                + "* { box-sizing: border-box; }\n"
                + "html, body { margin: 0; padding: 0; background: #ffffff; color: #1e293b; font-family: 'ResumeCJK', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', sans-serif; font-size: 9.8pt; line-height: 1.62; }\n"
                + "h1, h2, h3, p, ul { margin: 0; padding: 0; }\n"
                + "ul { list-style-type: none; padding-left: 0; }\n"
                + ".muted { color: #64748b; }\n"
                + ".accent { color: " + color + "; }\n"
                + ".section { margin-top: 15px; }\n"
                + ".item { margin-bottom: 11px; }\n"
                + ".item-head { width: 100%; border-collapse: collapse; margin-bottom: 3px; }\n"
                + ".item-head td { padding: 0; vertical-align: baseline; }\n"
                + ".item-title { font-weight: bold; font-size: 10.6pt; color: #0f172a; }\n"
                + ".item-role { font-weight: normal; font-size: 9.6pt; color: " + color + "; margin-left: 6px; }\n"
                + ".item-period { text-align: right; font-size: 8.8pt; color: #64748b; white-space: nowrap; }\n"
                + ".bullet-row { width: 100%; border-collapse: collapse; margin-bottom: 3px; }\n"
                + ".bullet-dot { width: 12px; vertical-align: top; color: " + color + "; font-weight: bold; font-size: 10pt; line-height: 1.5; }\n"
                + ".bullet-txt { vertical-align: top; color: #334155; font-size: 9.5pt; line-height: 1.58; }\n"
                + ".pill { display: inline-block; background: " + softBg + "; border: 1px solid " + softBorder + "; color: " + darkAccent + "; padding: 1.5px 8px; border-radius: 10px; font-size: 8.4pt; margin: 2px 5px 2px 0; }\n"
                + ".pill-dark { display: inline-block; background: " + tintHex(darkAccent, 0.16) + "; border: 1px solid " + tintHex(darkAccent, 0.34) + "; color: #f8fafc; padding: 1.5px 7px; border-radius: 4px; font-size: 8.2pt; margin: 2px 4px 3px 0; }\n"
                + ".pill-tech { display: inline-block; background: #f8fafc; border: 1px solid #cbd5e1; border-left: 3px solid " + color + "; color: #0f172a; padding: 1.5px 7px; border-radius: 3px; font-size: 8.3pt; margin: 2px 5px 3px 0; }\n"
                + ".summary-card { background: " + softBg + "; border-left: 3.5px solid " + color + "; padding: 9px 12px; border-radius: 0 6px 6px 0; color: #334155; font-size: 9.5pt; line-height: 1.65; }\n"
                + ".proj-card { background: #f8fafc; border: 1px solid #e2e8f0; border-radius: 6px; padding: 9px 12px; margin-bottom: 9px; }\n"
                + ".sec-modern { font-size: 11pt; font-weight: bold; color: #0f172a; border-left: 4px solid " + color + "; padding-left: 9px; margin-bottom: 9px; letter-spacing: 0.6px; }\n"
                + ".sec-exec { font-size: 11pt; font-weight: bold; color: " + color + "; border-bottom: 1.5px solid #e2e8f0; padding-bottom: 4px; margin-bottom: 9px; letter-spacing: 0.8px; }\n"
                + ".sec-side { font-size: 9.8pt; font-weight: bold; color: #ffffff; border-bottom: 1px solid " + tintHex(darkAccent, 0.34) + "; padding-bottom: 4px; margin-bottom: 8px; letter-spacing: 1px; }\n"
                + ".sec-tech { font-size: 10.6pt; font-weight: bold; color: #0f172a; background: #f1f5f9; border-left: 4px solid " + color + "; padding: 4px 10px; margin-bottom: 9px; letter-spacing: 0.5px; }\n"
                + ".sec-classic { font-size: 11pt; font-weight: bold; color: #0f172a; border-bottom: 1px solid #0f172a; padding-bottom: 3px; margin-bottom: 8px; letter-spacing: 1.5px; }\n"
                + "</style>\n"
                + "</head>\n"
                + "<body>\n"
                + body
                + "\n</body>\n</html>";
    }

    /**
     * 模板 1：现代极简（杂志级留白 + 柔和浅色卡片 + 左侧强调色条）
     */
    private String renderModernMinimalBody(ResumeContent c, String color, String softBg, String softBorder) {
        StringBuilder sb = new StringBuilder();
        sb.append("<div style=\"padding: 2px 0 12px 0; border-bottom: 2px solid ").append(color).append(";\">");
        sb.append("<table style=\"width:100%; border-collapse:collapse;\"><tr>");
        sb.append("<td style=\"vertical-align: bottom;\">");
        sb.append("<h1 style=\"font-size: 23pt; font-weight: bold; color: #0f172a; letter-spacing: 1px;\">")
                .append(esc(c.getBasicInfo().getName())).append("</h1>");
        if (!isBlank(c.getBasicInfo().getTitle())) {
            sb.append("<div style=\"margin-top: 4px;\"><span style=\"display:inline-block; background:")
                    .append(softBg).append("; color:").append(color).append("; border:1px solid ").append(softBorder)
                    .append("; padding: 2px 10px; border-radius: 12px; font-size: 9.5pt; font-weight: bold;\">")
                    .append(esc(c.getBasicInfo().getTitle())).append("</span></div>");
        }
        sb.append("</td>");
        sb.append("<td style=\"text-align: right; vertical-align: bottom; font-size: 8.8pt; color: #475569; line-height: 1.75;\">");
        List<String> contacts = buildContactList(c.getBasicInfo());
        int half = (contacts.size() + 1) / 2;
        if (!contacts.isEmpty()) {
            sb.append("<div>").append(esc(String.join("  ·  ", contacts.subList(0, half)))).append("</div>");
            if (half < contacts.size()) {
                sb.append("<div>").append(esc(String.join("  ·  ", contacts.subList(half, contacts.size())))).append("</div>");
            }
        }
        sb.append("</td></tr></table></div>");

        if (!isBlank(c.getSummary())) {
            sb.append("<div class=\"section\"><div class=\"summary-card\">")
                    .append(esc(c.getSummary())).append("</div></div>");
        }
        if (!c.getSkillGroups().isEmpty()) {
            sb.append("<div class=\"section\"><div class=\"sec-modern\">专业技能</div>");
            for (ResumeContent.SkillGroup sg : c.getSkillGroups()) {
                sb.append("<div style=\"margin-bottom: 5px;\"><strong style=\"font-size: 9.2pt; color:#0f172a; margin-right:6px;\">")
                        .append(esc(sg.getCategory())).append("</strong>");
                for (String item : sg.getItems()) {
                    sb.append("<span class=\"pill\">").append(esc(item)).append("</span>");
                }
                sb.append("</div>");
            }
            sb.append("</div>");
        }
        appendWorks(sb, c, "sec-modern", color, false);
        appendProjects(sb, c, "sec-modern", color, true);
        appendEducations(sb, c, "sec-modern");
        appendCerts(sb, c, "sec-modern");
        return sb.toString();
    }

    /**
     * 模板 2：高管双栏（31% 高定深色侧边栏 + 69% 纯白主工作区）
     */
    private String renderExecutiveTwoColBody(ResumeContent c, String color, String softBg, String softBorder, String darkAccent) {
        StringBuilder sb = new StringBuilder();
        sb.append("<table style=\"width: 100%; border-collapse: collapse; min-height: 296mm;\"><tr>");

        // 左侧高定深色侧边栏
        sb.append("<td style=\"width: 31%; background: ").append(darkAccent)
                .append("; color: #f8fafc; padding: 24px 18px; vertical-align: top;\">");
        sb.append("<div style=\"border-left: 3px solid #ffffff; padding-left: 10px; margin-bottom: 16px;\">");
        sb.append("<h1 style=\"font-size: 19pt; color: #ffffff; letter-spacing: 1px;\">")
                .append(esc(c.getBasicInfo().getName())).append("</h1>");
        if (!isBlank(c.getBasicInfo().getTitle())) {
            sb.append("<div style=\"font-size: 9.5pt; color: #e2e8f0; margin-top: 4px;\">")
                    .append(esc(c.getBasicInfo().getTitle())).append("</div>");
        }
        sb.append("</div>");

        // 联系方式
        List<String> contacts = buildContactList(c.getBasicInfo());
        if (!contacts.isEmpty()) {
            sb.append("<div style=\"margin-top: 14px;\"><div class=\"sec-side\">联系方式</div>");
            for (String line : contacts) {
                sb.append("<div style=\"font-size: 8.6pt; color: #f1f5f9; margin-bottom: 5px;\">▪ ")
                        .append(esc(line)).append("</div>");
            }
            sb.append("</div>");
        }

        // 侧边技能
        if (!c.getSkillGroups().isEmpty()) {
            sb.append("<div style=\"margin-top: 18px;\"><div class=\"sec-side\">核心技能</div>");
            for (ResumeContent.SkillGroup sg : c.getSkillGroups()) {
                sb.append("<div style=\"margin-bottom: 8px;\"><div style=\"font-size: 8.6pt; font-weight: bold; color: #cbd5e1; margin-bottom: 3px;\">")
                        .append(esc(sg.getCategory())).append("</div><div>");
                for (String item : sg.getItems()) {
                    sb.append("<span class=\"pill-dark\">").append(esc(item)).append("</span>");
                }
                sb.append("</div></div>");
            }
            sb.append("</div>");
        }

        // 侧边教育
        if (!c.getEducations().isEmpty()) {
            sb.append("<div style=\"margin-top: 18px;\"><div class=\"sec-side\">教育背景</div>");
            for (ResumeContent.Education e : c.getEducations()) {
                sb.append("<div style=\"margin-bottom: 9px; font-size: 8.8pt;\">")
                        .append("<div style=\"font-weight: bold; color: #ffffff;\">").append(esc(e.getSchool())).append("</div>")
                        .append("<div style=\"color: #e2e8f0;\">").append(esc(e.getMajor())).append(" · ").append(esc(e.getDegree())).append("</div>")
                        .append("<div style=\"color: #cbd5e1; font-size: 8.2pt;\">").append(esc(e.getPeriod())).append("</div>");
                if (!isBlank(e.getHonors())) {
                    sb.append("<div style=\"color: #e2e8f0; font-size: 8.2pt; margin-top: 2px;\">").append(esc(e.getHonors())).append("</div>");
                }
                sb.append("</div>");
            }
            sb.append("</div>");
        }

        // 侧边证书
        if (!c.getCertifications().isEmpty()) {
            sb.append("<div style=\"margin-top: 18px;\"><div class=\"sec-side\">证书与荣誉</div>");
            for (String cert : c.getCertifications()) {
                sb.append("<div style=\"font-size: 8.6pt; color: #f1f5f9; margin-bottom: 4px;\">• ")
                        .append(esc(cert)).append("</div>");
            }
            sb.append("</div>");
        }
        sb.append("</td>");

        // 右侧主工作区
        sb.append("<td style=\"width: 69%; background: #ffffff; padding: 24px 22px; vertical-align: top;\">");
        if (!isBlank(c.getSummary())) {
            sb.append("<div style=\"margin-bottom: 14px;\"><div class=\"sec-exec\">个人简介</div><div class=\"summary-card\">")
                    .append(esc(c.getSummary())).append("</div></div>");
        }
        appendWorks(sb, c, "sec-exec", color, false);
        appendProjects(sb, c, "sec-exec", color, true);
        sb.append("</td></tr></table>");
        return sb.toString();
    }

    /**
     * 模板 3：技术极客（深空炭黑通栏 Header + 彩色左边条技能矩阵 + 卡片式项目）
     */
    private String renderTechDevBody(ResumeContent c, String color, String softBg, String softBorder) {
        StringBuilder sb = new StringBuilder();
        // 深色通栏 Header
        sb.append("<div style=\"background: #0f172a; color: #f8fafc; padding: 20px 24px; border-bottom: 4px solid ").append(color).append(";\">");
        sb.append("<table style=\"width:100%; border-collapse:collapse;\"><tr><td>");
        sb.append("<h1 style=\"font-size: 21pt; color: #ffffff; letter-spacing: 1px;\">")
                .append(esc(c.getBasicInfo().getName())).append("</h1>");
        if (!isBlank(c.getBasicInfo().getTitle())) {
            sb.append("<div style=\"margin-top: 4px; font-size: 10.5pt; color: #94a3b8;\"><span style=\"color:")
                    .append(color).append("; font-weight: bold;\">&gt;_</span> ")
                    .append(esc(c.getBasicInfo().getTitle())).append("</div>");
        }
        sb.append("</td><td style=\"text-align:right; vertical-align:bottom; font-size: 8.6pt; color: #cbd5e1; line-height:1.75;\">");
        List<String> contacts = buildContactList(c.getBasicInfo());
        int half = (contacts.size() + 1) / 2;
        if (!contacts.isEmpty()) {
            sb.append("<div>").append(esc(String.join("  |  ", contacts.subList(0, half)))).append("</div>");
            if (half < contacts.size()) {
                sb.append("<div>").append(esc(String.join("  |  ", contacts.subList(half, contacts.size())))).append("</div>");
            }
        }
        sb.append("</td></tr></table></div>");

        // 正文容器
        sb.append("<div style=\"padding: 14px 24px 20px 24px;\">");
        if (!isBlank(c.getSummary())) {
            sb.append("<div class=\"section\" style=\"margin-top:4px;\"><div class=\"sec-tech\">01 / 个人概览</div><p style=\"color:#334155; padding:0 4px;\">")
                    .append(esc(c.getSummary())).append("</p></div>");
        }
        if (!c.getSkillGroups().isEmpty()) {
            sb.append("<div class=\"section\"><div class=\"sec-tech\">02 / 技术栈矩阵</div>");
            for (ResumeContent.SkillGroup sg : c.getSkillGroups()) {
                sb.append("<div style=\"margin-bottom: 6px; padding: 0 4px;\"><strong style=\"font-size: 9.2pt; color:#0f172a; margin-right:6px;\">")
                        .append(esc(sg.getCategory())).append("</strong>");
                for (String item : sg.getItems()) {
                    sb.append("<span class=\"pill-tech\">").append(esc(item)).append("</span>");
                }
                sb.append("</div>");
            }
            sb.append("</div>");
        }
        appendWorks(sb, c, "sec-tech", color, true);
        appendProjects(sb, c, "sec-tech", color, true);
        appendEducations(sb, c, "sec-tech");
        appendCerts(sb, c, "sec-tech");
        sb.append("</div>");
        return sb.toString();
    }

    /**
     * 模板 4：经典名校/投行商务风（居中对称双线抬头 + 克制高级）
     */
    private String renderClassicCleanBody(ResumeContent c, String color, String softBg) {
        StringBuilder sb = new StringBuilder();
        sb.append("<div style=\"text-align: center; padding-bottom: 11px; border-bottom: 2.5px solid #0f172a;\">");
        sb.append("<div style=\"border-bottom: 1px solid #cbd5e1; padding-bottom: 10px;\">");
        sb.append("<h1 style=\"font-size: 22pt; color: #0f172a; letter-spacing: 3px;\">")
                .append(esc(c.getBasicInfo().getName())).append("</h1>");
        if (!isBlank(c.getBasicInfo().getTitle())) {
            sb.append("<div style=\"font-size: 10.5pt; color: ").append(color).append("; font-weight: bold; margin-top: 4px; letter-spacing: 1px;\">")
                    .append(esc(c.getBasicInfo().getTitle())).append("</div>");
        }
        List<String> contacts = buildContactList(c.getBasicInfo());
        if (!contacts.isEmpty()) {
            sb.append("<div class=\"muted\" style=\"font-size: 8.8pt; margin-top: 6px;\">")
                    .append(esc(String.join("   |   ", contacts))).append("</div>");
        }
        sb.append("</div></div>");

        if (!isBlank(c.getSummary())) {
            sb.append("<div class=\"section\"><div class=\"sec-classic\">个人简介</div><p style=\"color:#334155;\">")
                    .append(esc(c.getSummary())).append("</p></div>");
        }
        if (!c.getSkillGroups().isEmpty()) {
            sb.append("<div class=\"section\"><div class=\"sec-classic\">专业技能</div>");
            for (ResumeContent.SkillGroup sg : c.getSkillGroups()) {
                sb.append("<div style=\"margin-bottom: 4px;\"><strong style=\"color:#0f172a;\">")
                        .append(esc(sg.getCategory())).append("：</strong><span style=\"color:#334155;\">")
                        .append(esc(String.join(" / ", sg.getItems()))).append("</span></div>");
            }
            sb.append("</div>");
        }
        appendWorks(sb, c, "sec-classic", color, false);
        appendProjects(sb, c, "sec-classic", color, false);
        appendEducations(sb, c, "sec-classic");
        appendCerts(sb, c, "sec-classic");
        return sb.toString();
    }

    private void appendWorks(StringBuilder sb, ResumeContent c, String secClass, String color, boolean numbered) {
        if (c.getWorkExperiences().isEmpty()) return;
        sb.append("<div class=\"section\"><div class=\"").append(secClass).append("\">")
                .append(numbered ? "03 / 工作经历" : "工作经历").append("</div>");
        for (ResumeContent.WorkExperience w : c.getWorkExperiences()) {
            sb.append("<div class=\"item\" style=\"border-left: 2px solid #e2e8f0; padding-left: 11px; margin-left: 3px;\">");
            sb.append("<table class=\"item-head\"><tr><td><span class=\"item-title\">")
                    .append(esc(w.getCompany())).append("</span><span class=\"item-role\">")
                    .append(esc(w.getRole())).append("</span></td><td class=\"item-period\">")
                    .append(esc(w.getPeriod())).append("</td></tr></table>");
            for (String h : w.getHighlights()) {
                appendStyledBullet(sb, h);
            }
            sb.append("</div>");
        }
        sb.append("</div>");
    }

    private void appendProjects(StringBuilder sb, ResumeContent c, String secClass, String color, boolean asCard) {
        if (c.getProjectExperiences().isEmpty()) return;
        sb.append("<div class=\"section\"><div class=\"").append(secClass).append("\">")
                .append("sec-tech".equals(secClass) ? "04 / 核心项目" : "项目经历").append("</div>");
        for (ResumeContent.ProjectExperience p : c.getProjectExperiences()) {
            sb.append(asCard ? "<div class=\"proj-card\">" : "<div class=\"item\">");
            sb.append("<table class=\"item-head\"><tr><td><span class=\"item-title\">")
                    .append(esc(p.getName())).append("</span><span class=\"item-role\">")
                    .append(esc(p.getRole())).append("</span></td><td class=\"item-period\">")
                    .append(esc(p.getPeriod())).append("</td></tr></table>");
            if (!isBlank(p.getTechStack())) {
                sb.append("<div style=\"font-size: 8.5pt; color: ").append(color).append("; font-weight: bold; margin-bottom: 3px;\">技术栈：")
                        .append(esc(p.getTechStack())).append("</div>");
            }
            if (!isBlank(p.getDescription())) {
                sb.append("<div class=\"muted\" style=\"font-size: 9pt; margin-bottom: 4px;\">")
                        .append(esc(p.getDescription())).append("</div>");
            }
            for (String h : p.getHighlights()) {
                appendStyledBullet(sb, h);
            }
            sb.append("</div>");
        }
        sb.append("</div>");
    }

    private void appendEducations(StringBuilder sb, ResumeContent c, String secClass) {
        if (c.getEducations().isEmpty()) return;
        sb.append("<div class=\"section\"><div class=\"").append(secClass).append("\">")
                .append("sec-tech".equals(secClass) ? "05 / 教育背景" : "教育背景").append("</div>");
        for (ResumeContent.Education e : c.getEducations()) {
            sb.append("<table class=\"item-head\" style=\"margin-bottom:5px;\"><tr><td><span class=\"item-title\">")
                    .append(esc(e.getSchool())).append("</span> <span style=\"color:#334155;\">· ")
                    .append(esc(e.getMajor())).append("（").append(esc(e.getDegree())).append("）</span>")
                    .append(isBlank(e.getHonors()) ? "" : " <span class=\"muted\" style=\"font-size:8.8pt;\">| " + esc(e.getHonors()) + "</span>")
                    .append("</td><td class=\"item-period\">").append(esc(e.getPeriod())).append("</td></tr></table>");
        }
        sb.append("</div>");
    }

    private void appendCerts(StringBuilder sb, ResumeContent c, String secClass) {
        if (c.getCertifications().isEmpty()) return;
        sb.append("<div class=\"section\"><div class=\"").append(secClass).append("\">")
                .append("sec-tech".equals(secClass) ? "06 / 证书与荣誉" : "证书与荣誉").append("</div>");
        for (String cert : c.getCertifications()) {
            appendStyledBullet(sb, cert);
        }
        sb.append("</div>");
    }

    private void appendStyledBullet(StringBuilder sb, String text) {
        sb.append("<table class=\"bullet-row\"><tr><td class=\"bullet-dot\">•</td><td class=\"bullet-txt\">")
                .append(esc(text)).append("</td></tr></table>");
    }

    private void addDocxSectionTitle(XWPFDocument word, String title, String hexColor) {
        XWPFParagraph p = word.createParagraph();
        p.setSpacingBefore(180);
        p.setSpacingAfter(80);
        CTPBdr bdr = p.getCTP().isSetPPr() && p.getCTP().getPPr().isSetPBdr()
                ? p.getCTP().getPPr().getPBdr()
                : p.getCTP().addNewPPr().addNewPBdr();
        CTBorder bottom = bdr.addNewBottom();
        bottom.setVal(STBorder.SINGLE);
        bottom.setSz(BigInteger.valueOf(10));
        bottom.setColor(hexColor);
        bottom.setSpace(BigInteger.valueOf(4));

        XWPFRun r = p.createRun();
        r.setText(title);
        r.setBold(true);
        r.setFontSize(12);
        r.setColor(hexColor);
        r.setFontFamily("Microsoft YaHei");
    }

    private void addDocxBullet(XWPFDocument word, String text, String hexColor) {
        XWPFParagraph p = word.createParagraph();
        p.setIndentationLeft(260);
        p.setSpacingAfter(45);
        XWPFRun dot = p.createRun();
        dot.setText("•  ");
        dot.setBold(true);
        dot.setFontSize(10);
        dot.setColor(hexColor);
        dot.setFontFamily("Microsoft YaHei");

        XWPFRun r = p.createRun();
        r.setText(text);
        r.setFontSize(10);
        r.setColor("1E293B");
        r.setFontFamily("Microsoft YaHei");
    }

    private File detectCjkFont() {
        for (String path : CJK_FONT_CANDIDATES) {
            File f = new File(path);
            if (f.exists() && f.isFile()) {
                return f;
            }
        }
        return null;
    }

    private List<String> buildContactList(ResumeContent.BasicInfo b) {
        List<String> list = new ArrayList<>();
        if (!isBlank(b.getYearsOfExp())) list.add(b.getYearsOfExp());
        if (!isBlank(b.getLocation())) list.add(b.getLocation());
        if (!isBlank(b.getPhone())) list.add(b.getPhone());
        if (!isBlank(b.getEmail())) list.add(b.getEmail());
        if (!isBlank(b.getWebsite())) list.add(b.getWebsite());
        return list;
    }

    /** 将主色与白色混合，生成柔和浅底色 */
    private String tintHex(String hex, double whiteRatio) {
        int[] rgb = parseHex(hex);
        int r = (int) Math.round(rgb[0] * (1 - whiteRatio) + 255 * whiteRatio);
        int g = (int) Math.round(rgb[1] * (1 - whiteRatio) + 255 * whiteRatio);
        int b = (int) Math.round(rgb[2] * (1 - whiteRatio) + 255 * whiteRatio);
        return String.format("#%02x%02x%02x", clamp(r), clamp(g), clamp(b));
    }

    /** 将主色加深，生成沉稳高定深色（用于双栏侧边栏与胶囊文字） */
    private String shadeHex(String hex, double darkRatio) {
        int[] rgb = parseHex(hex);
        int r = (int) Math.round(rgb[0] * (1 - darkRatio) + 15 * darkRatio);
        int g = (int) Math.round(rgb[1] * (1 - darkRatio) + 23 * darkRatio);
        int b = (int) Math.round(rgb[2] * (1 - darkRatio) + 42 * darkRatio);
        return String.format("#%02x%02x%02x", clamp(r), clamp(g), clamp(b));
    }

    private int[] parseHex(String hex) {
        String c = cleanHex(hex);
        return new int[]{
                Integer.parseInt(c.substring(0, 2), 16),
                Integer.parseInt(c.substring(2, 4), 16),
                Integer.parseInt(c.substring(4, 6), 16)
        };
    }

    private int clamp(int v) {
        return Math.max(0, Math.min(255, v));
    }

    private String cleanHex(String color) {
        if (color != null && color.matches("^#[0-9a-fA-F]{6}$")) {
            return color.substring(1).toUpperCase();
        }
        return "2563EB";
    }

    private boolean isBlank(String s) {
        return s == null || s.isBlank();
    }

    private String safe(String s, String fallback) {
        return isBlank(s) ? fallback : s.trim();
    }

    private String esc(String s) {
        if (s == null) return "";
        return s.replace("&", "&amp;")
                .replace("<", "&lt;")
                .replace(">", "&gt;")
                .replace("\"", "&quot;")
                .replace("'", "&#39;");
    }
}
