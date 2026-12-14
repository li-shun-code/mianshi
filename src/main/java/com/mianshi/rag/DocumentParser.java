package com.mianshi.rag;

import org.apache.pdfbox.Loader;
import org.apache.pdfbox.pdmodel.PDDocument;
import org.apache.pdfbox.text.PDFTextStripper;
import org.springframework.stereotype.Component;
import org.w3c.dom.Document;
import org.w3c.dom.Element;
import org.w3c.dom.NodeList;

import javax.xml.parsers.DocumentBuilderFactory;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.Charset;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Extracts clean plain/markdown text from .md, .txt, .pdf, and .docx files.
 */
@Component
public class DocumentParser {

    private static final Set<String> SUPPORTED_EXTS = Set.of("md", "markdown", "txt", "pdf", "docx");

    public boolean isSupportedDocument(String fileName) {
        String ext = getExtension(fileName);
        return SUPPORTED_EXTS.contains(ext);
    }

    public String getExtension(String fileName) {
        if (fileName == null) {
            return "";
        }
        int dot = fileName.lastIndexOf('.');
        if (dot < 0 || dot == fileName.length() - 1) {
            return "";
        }
        return fileName.substring(dot + 1).toLowerCase(Locale.ROOT);
    }

    public String parseText(Path filePath) {
        String ext = getExtension(filePath.getFileName().toString());
        return switch (ext) {
            case "md", "markdown", "txt" -> readTextWithCharsetFallback(filePath);
            case "pdf" -> parsePdf(filePath);
            case "docx" -> parseDocx(filePath);
            default -> throw new IllegalArgumentException("不支持的文档格式: " + ext);
        };
    }

    private String readTextWithCharsetFallback(Path filePath) {
        try {
            byte[] bytes = Files.readAllBytes(filePath);
            try {
                return StandardCharsets.UTF_8.newDecoder()
                        .onMalformedInput(CodingErrorAction.REPORT)
                        .onUnmappableCharacter(CodingErrorAction.REPORT)
                        .decode(ByteBuffer.wrap(bytes))
                        .toString();
            } catch (CharacterCodingException e) {
                return new String(bytes, Charset.forName("GB18030"));
            }
        } catch (Exception e) {
            throw new IllegalStateException("读取文本文件失败: " + filePath.getFileName(), e);
        }
    }

    private String parsePdf(Path filePath) {
        try (PDDocument doc = Loader.loadPDF(filePath.toFile())) {
            PDFTextStripper stripper = new PDFTextStripper();
            return stripper.getText(doc);
        } catch (Exception e) {
            throw new IllegalStateException("解析 PDF 文件失败: " + filePath.getFileName(), e);
        }
    }

    private String parseDocx(Path filePath) {
        try (ZipFile zip = new ZipFile(filePath.toFile(), StandardCharsets.UTF_8)) {
            ZipEntry entry = zip.getEntry("word/document.xml");
            if (entry == null) {
                throw new IllegalArgumentException("无效的 DOCX 文件（缺少 word/document.xml）");
            }
            DocumentBuilderFactory factory = DocumentBuilderFactory.newInstance();
            factory.setNamespaceAware(true);
            factory.setFeature("http://apache.org/xml/features/disallow-doctype-decl", true);
            try (InputStream is = zip.getInputStream(entry)) {
                Document xml = factory.newDocumentBuilder().parse(is);
                NodeList paragraphs = xml.getElementsByTagNameNS("*", "p");
                StringBuilder sb = new StringBuilder();
                for (int i = 0; i < paragraphs.getLength(); i++) {
                    Element p = (Element) paragraphs.item(i);
                    String headingPrefix = detectDocxHeadingPrefix(p);
                    NodeList texts = p.getElementsByTagNameNS("*", "t");
                    StringBuilder line = new StringBuilder();
                    for (int j = 0; j < texts.getLength(); j++) {
                        line.append(texts.item(j).getTextContent());
                    }
                    String trimmed = line.toString().trim();
                    if (!trimmed.isEmpty()) {
                        if (!headingPrefix.isEmpty()) {
                            sb.append(headingPrefix).append(' ');
                        }
                        sb.append(trimmed).append("\n\n");
                    }
                }
                return sb.toString();
            }
        } catch (Exception e) {
            throw new IllegalStateException("解析 DOCX 文件失败: " + filePath.getFileName(), e);
        }
    }

    private String detectDocxHeadingPrefix(Element paragraph) {
        NodeList styles = paragraph.getElementsByTagNameNS("*", "pStyle");
        if (styles.getLength() == 0) {
            return "";
        }
        Element style = (Element) styles.item(0);
        String val = style.getAttributeNS("*", "val");
        if (val == null || val.isEmpty()) {
            val = style.getAttribute("w:val");
        }
        if (val == null) {
            return "";
        }
        String lower = val.toLowerCase(Locale.ROOT);
        if (lower.contains("heading1") || lower.equals("1")) return "#";
        if (lower.contains("heading2") || lower.equals("2")) return "##";
        if (lower.contains("heading3") || lower.equals("3")) return "###";
        if (lower.contains("heading4") || lower.equals("4")) return "####";
        return "";
    }
}
