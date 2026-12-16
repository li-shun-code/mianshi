/**
 * 纯本地零云端依赖办公文档核心引擎（OOXML .pptx / .docx / .xlsx + .csv）
 *
 * 能力覆盖：
 * 1. 标准 PKZIP 打包（IEEE 802.3 CRC32）与解包（支持 STORE 与原生 DecompressionStream DEFLATE）
 * 2. 生成真实、可在 PowerPoint / Keynote / Word / Pages / Excel / Numbers / WPS 打开编辑的 OOXML 二进制文件
 * 3. 解析 .pptx / .docx / .xlsx / .csv 为结构化 JSON 与 Markdown 文本，支持往返校验与 AI 二次加工
 * 4. 提取对话消息中的 ```office-pptx / ```office-docx / ```office-xlsx 蓝图并构造 AI 生成/改写/互转指令
 */

export type OfficeDocKind = 'pptx' | 'docx' | 'xlsx' | 'csv' | 'pdf';

export interface PptxSlideSpec {
  layout?: 'cover' | 'bullets' | 'two-column' | 'table' | 'summary';
  title: string;
  subtitle?: string;
  bullets?: string[];
  leftTitle?: string;
  leftBullets?: string[];
  rightTitle?: string;
  rightBullets?: string[];
  headers?: string[];
  rows?: string[][];
  notes?: string;
}

export interface PptxDeckSpec {
  title: string;
  subtitle?: string;
  author?: string;
  theme?: 'steel' | 'slate' | 'emerald';
  slides: PptxSlideSpec[];
}

export type DocxBlock =
  | { type: 'heading'; level?: 1 | 2 | 3; text: string }
  | { type: 'paragraph'; text: string }
  | { type: 'bullets'; items: string[] }
  | { type: 'callout'; title?: string; text: string }
  | { type: 'table'; headers: string[]; rows: string[][] };

export interface DocxDocumentSpec {
  title: string;
  subtitle?: string;
  author?: string;
  blocks: DocxBlock[];
}

export interface XlsxSheetSpec {
  name: string;
  headers: string[];
  rows: Array<Array<string | number | boolean | null>>;
  freezeHeader?: boolean;
}

export interface XlsxWorkbookSpec {
  title: string;
  author?: string;
  sheets: XlsxSheetSpec[];
}

export interface ParsedOfficeSlide {
  index: number;
  title: string;
  lines: string[];
  notes?: string;
}

export interface ParsedOfficeSheet {
  name: string;
  headers: string[];
  rows: string[][];
}

export interface ParsedOfficeDocument {
  fileName: string;
  kind: OfficeDocKind;
  format?: OfficeDocKind;
  plainText: string;
  markdown?: string;
  summary: string;
  slides: ParsedOfficeSlide[];
  sheets: ParsedOfficeSheet[];
  paragraphs: string[];
}

export type OfficeBlueprint =
  | { kind: 'pptx'; title: string; spec: PptxDeckSpec }
  | { kind: 'docx'; title: string; spec: DocxDocumentSpec }
  | { kind: 'xlsx'; title: string; spec: XlsxWorkbookSpec };

export const MAX_OFFICE_FILE_BYTES = 25 * 1024 * 1024;
const MAX_UNCOMPRESSED_ZIP_BYTES = 60 * 1024 * 1024;

// ============================================================================
// XML & 编解码工具
// ============================================================================

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8');

export function escapeXml(raw: unknown): string {
  const s = String(raw ?? '').replace(/[\x00-\x08\x0B\x0C\x0E-\x1F\x7F]/g, '');
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

export function unescapeXml(raw: string): string {
  return raw
    .replace(/&#x([0-9a-fA-F]+);/g, (_, hex) => {
      const code = parseInt(hex, 16);
      return Number.isFinite(code) ? String.fromCodePoint(code) : '';
    })
    .replace(/&#(\d+);/g, (_, dec) => {
      const code = parseInt(dec, 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : '';
    })
    .replace(/&apos;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&gt;/g, '>')
    .replace(/&lt;/g, '<')
    .replace(/&amp;/g, '&');
}

export function uint8ArrayToBase64(bytes: Uint8Array): string {
  let binary = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const sub = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
    binary += String.fromCharCode(...sub);
  }
  if (typeof btoa === 'function') {
    return btoa(binary);
  }
  // Node.js 兜底
  const g = globalThis as unknown as { Buffer?: { from: (b: Uint8Array) => { toString: (e: string) => string } } };
  if (g.Buffer) {
    return g.Buffer.from(bytes).toString('base64');
  }
  throw new Error('当前环境不支持 Base64 编码');
}

export function downloadBinaryInBrowser(fileName: string, bytes: Uint8Array, mimeType: string) {
  if (typeof document === 'undefined' || typeof URL === 'undefined') return;
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const blob = new Blob([copy.buffer], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1500);
}

// ============================================================================
// 标准 PKZIP 打包（STORE + CRC32）与解包（STORE + DEFLATE）
// ============================================================================

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = (c & 1) !== 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    crc = CRC_TABLE[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

export interface ZipInputEntry {
  name: string;
  content: string | Uint8Array;
}

export function createZipBuffer(entries: ZipInputEntry[]): Uint8Array {
  const localParts: Uint8Array[] = [];
  const centralParts: Uint8Array[] = [];
  let offset = 0;

  for (const entry of entries) {
    const nameBytes = encoder.encode(entry.name);
    const dataBytes = typeof entry.content === 'string' ? encoder.encode(entry.content) : entry.content;
    const checksum = crc32(dataBytes);
    const size = dataBytes.length;

    // Local File Header (30 bytes + name)
    const localHeader = new Uint8Array(30 + nameBytes.length);
    const lv = new DataView(localHeader.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true); // version needed: 2.0
    lv.setUint16(6, 0x0800, true); // UTF-8 filename flag
    lv.setUint16(8, 0, true); // STORE
    lv.setUint16(10, 0, true); // mod time
    lv.setUint16(12, 0x5821, true); // mod date
    lv.setUint32(14, checksum, true);
    lv.setUint32(18, size, true);
    lv.setUint32(22, size, true);
    lv.setUint16(26, nameBytes.length, true);
    lv.setUint16(28, 0, true);
    localHeader.set(nameBytes, 30);

    localParts.push(localHeader, dataBytes);

    // Central Directory Header (46 bytes + name)
    const centralHeader = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(centralHeader.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true); // version made by
    cv.setUint16(6, 20, true); // version needed
    cv.setUint16(8, 0x0800, true); // UTF-8 flag
    cv.setUint16(10, 0, true); // STORE
    cv.setUint16(12, 0, true);
    cv.setUint16(14, 0x5821, true);
    cv.setUint32(16, checksum, true);
    cv.setUint32(20, size, true);
    cv.setUint32(24, size, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint16(30, 0, true);
    cv.setUint16(32, 0, true);
    cv.setUint16(34, 0, true);
    cv.setUint16(36, 0, true);
    cv.setUint32(38, 0, true);
    cv.setUint32(42, offset, true);
    centralHeader.set(nameBytes, 46);
    centralParts.push(centralHeader);

    offset += localHeader.length + dataBytes.length;
  }

  const centralSize = centralParts.reduce((sum, p) => sum + p.length, 0);
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(4, 0, true);
  ev.setUint16(6, 0, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, centralSize, true);
  ev.setUint32(16, offset, true);
  ev.setUint16(20, 0, true);

  const totalLen = offset + centralSize + eocd.length;
  const out = new Uint8Array(totalLen);
  let cursor = 0;
  for (const p of localParts) {
    out.set(p, cursor);
    cursor += p.length;
  }
  for (const p of centralParts) {
    out.set(p, cursor);
    cursor += p.length;
  }
  out.set(eocd, cursor);
  return out;
}

async function inflateRawBytes(compressed: Uint8Array): Promise<Uint8Array> {
  if (typeof DecompressionStream !== 'undefined') {
    const ds = new DecompressionStream('deflate-raw');
    const copy = new Uint8Array(compressed.byteLength);
    copy.set(compressed);
    const stream = new Blob([copy.buffer]).stream().pipeThrough(ds);
    const ab = await new Response(stream).arrayBuffer();
    return new Uint8Array(ab);
  }
  throw new Error('当前运行环境不支持 DEFLATE 解压');
}

export async function readZipEntries(bytes: Uint8Array): Promise<Map<string, Uint8Array>> {
  if (!bytes || bytes.length < 22 || bytes[0] !== 0x50 || bytes[1] !== 0x4b) {
    throw new Error('文件不是有效的 OOXML/ZIP 归档，可能已损坏或格式不受支持');
  }
  if (bytes.length > MAX_OFFICE_FILE_BYTES) {
    throw new Error(`文件超过 ${Math.round(MAX_OFFICE_FILE_BYTES / 1024 / 1024)}MB 大小限制`);
  }

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

  // 从末尾向前寻找 EOCD (0x06054b50)
  let eocdOffset = -1;
  const minOffset = Math.max(0, bytes.length - 65557);
  for (let i = bytes.length - 22; i >= minOffset; i--) {
    if (view.getUint32(i, true) === 0x06054b50) {
      eocdOffset = i;
      break;
    }
  }
  if (eocdOffset < 0) {
    throw new Error('ZIP 目录索引损坏（缺少 EOCD 记录）');
  }

  const entryCount = view.getUint16(eocdOffset + 10, true);
  const centralDirOffset = view.getUint32(eocdOffset + 16, true);
  if (centralDirOffset >= bytes.length) {
    throw new Error('ZIP 中央目录偏移非法，文件可能已损坏');
  }

  const map = new Map<string, Uint8Array>();
  let cursor = centralDirOffset;
  let totalUncompressed = 0;

  for (let i = 0; i < entryCount; i++) {
    if (cursor + 46 > bytes.length || view.getUint32(cursor, true) !== 0x02014b50) {
      throw new Error('ZIP 中央目录条目损坏');
    }
    const method = view.getUint16(cursor + 10, true);
    const compressedSize = view.getUint32(cursor + 20, true);
    const uncompressedSize = view.getUint32(cursor + 24, true);
    const nameLen = view.getUint16(cursor + 28, true);
    const extraLen = view.getUint16(cursor + 30, true);
    const commentLen = view.getUint16(cursor + 32, true);
    const localHeaderOffset = view.getUint32(cursor + 42, true);

    const name = decoder.decode(bytes.subarray(cursor + 46, cursor + 46 + nameLen));
    cursor += 46 + nameLen + extraLen + commentLen;

    if (name.endsWith('/')) continue;
    totalUncompressed += uncompressedSize;
    if (totalUncompressed > MAX_UNCOMPRESSED_ZIP_BYTES) {
      throw new Error('压缩包解压后体积超过安全上限（60MB），已拒绝解析');
    }

    if (localHeaderOffset + 30 > bytes.length || view.getUint32(localHeaderOffset, true) !== 0x04034b50) {
      throw new Error(`ZIP 条目本地头损坏：${name}`);
    }
    const localNameLen = view.getUint16(localHeaderOffset + 26, true);
    const localExtraLen = view.getUint16(localHeaderOffset + 28, true);
    const dataStart = localHeaderOffset + 30 + localNameLen + localExtraLen;
    const dataEnd = dataStart + compressedSize;
    if (dataEnd > bytes.length) {
      throw new Error(`ZIP 条目数据越界：${name}`);
    }

    const rawSlice = bytes.subarray(dataStart, dataEnd);
    if (method === 0) {
      map.set(name, new Uint8Array(rawSlice));
    } else if (method === 8) {
      const inflated = await inflateRawBytes(rawSlice);
      map.set(name, inflated);
    } else {
      throw new Error(`不支持的 ZIP 压缩方式 (${method})：${name}`);
    }
  }

  return map;
}

// ============================================================================
// 1. 真实 .pptx 生成器 (OpenXML PresentationML, 16:9 宽屏)
// ============================================================================

const PPTX_THEMES = {
  steel: { primary: '336699', dark: '0F172A', body: '334155', muted: '64748B', bg: 'F8FAFC', accentBg: 'EFF6FF', border: 'CBD5E1' },
  slate: { primary: '1E293B', dark: '0F172A', body: '334155', muted: '64748B', bg: 'F8FAFC', accentBg: 'F1F5F9', border: 'CBD5E1' },
  emerald: { primary: '0F766E', dark: '0F172A', body: '334155', muted: '64748B', bg: 'F8FAFC', accentBg: 'F0FDFA', border: 'CBD5E1' },
};

function pptxTextBoxXml(opts: {
  id: number;
  name: string;
  x: number;
  y: number;
  cx: number;
  cy: number;
  paragraphs: Array<{ text: string; fontSize?: number; bold?: boolean; color?: string; align?: 'l' | 'ctr' | 'r'; bullet?: boolean }>;
  fillHex?: string;
  borderHex?: string;
}): string {
  const fillXml = opts.fillHex
    ? `<a:solidFill><a:srgbClr val="${opts.fillHex}"/></a:solidFill>`
    : '<a:noFill/>';
  const lineXml = opts.borderHex
    ? `<a:ln w="12700"><a:solidFill><a:srgbClr val="${opts.borderHex}"/></a:solidFill></a:ln>`
    : '<a:ln><a:noFill/></a:ln>';
  const pXml = opts.paragraphs
    .map((p) => {
      const sz = Math.round((p.fontSize ?? 18) * 100);
      const b = p.bold ? ' b="1"' : '';
      const clr = p.color ?? '1E293B';
      const algn = p.align ?? 'l';
      const bulletXml = p.bullet
        ? '<a:buFont typeface="Arial"/><a:buChar char="•"/>'
        : '<a:buNone/>';
      const marL = p.bullet ? ' marL="285750" indent="-171450"' : '';
      return `<a:p><a:pPr algn="${algn}"${marL}><a:spcAft><a:spcPts val="800"/></a:spcAft>${bulletXml}</a:pPr><a:r><a:rPr lang="zh-CN" sz="${sz}"${b} dirty="0"><a:solidFill><a:srgbClr val="${clr}"/></a:solidFill><a:latin typeface="Microsoft YaHei"/><a:ea typeface="Microsoft YaHei"/></a:rPr><a:t>${escapeXml(p.text)}</a:t></a:r></a:p>`;
    })
    .join('');

  return `<p:sp>
    <p:nvSpPr><p:cNvPr id="${opts.id}" name="${escapeXml(opts.name)}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>
    <p:spPr>
      <a:xfrm><a:off x="${opts.x}" y="${opts.y}"/><a:ext cx="${opts.cx}" cy="${opts.cy}"/></a:xfrm>
      <a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>
      ${fillXml}${lineXml}
    </p:spPr>
    <p:txBody>
      <a:bodyPr wrap="square" lIns="140000" tIns="100000" rIns="140000" bIns="100000"/>
      <a:lstStyle/>
      ${pXml || '<a:p><a:endParaRPr lang="zh-CN"/></a:p>'}
    </p:txBody>
  </p:sp>`;
}

function pptxTableXml(opts: {
  id: number;
  x: number;
  y: number;
  cx: number;
  cy: number;
  headers: string[];
  rows: string[][];
  primaryHex: string;
}): string {
  const colCount = Math.max(opts.headers.length, ...opts.rows.map((r) => r.length), 1);
  const colWidth = Math.floor(opts.cx / colCount);
  const gridCols = Array.from({ length: colCount }, () => `<a:gridCol w="${colWidth}"/>`).join('');

  const makeRow = (cells: string[], isHeader: boolean, rowIdx: number) => {
    const bg = isHeader ? opts.primaryHex : rowIdx % 2 === 0 ? 'FFFFFF' : 'F8FAFC';
    const fg = isHeader ? 'FFFFFF' : '1E293B';
    const bold = isHeader ? ' b="1"' : '';
    const tcs = Array.from({ length: colCount }, (_, ci) => {
      const val = cells[ci] ?? '';
      return `<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="zh-CN" sz="1300"${bold}><a:solidFill><a:srgbClr val="${fg}"/></a:solidFill><a:ea typeface="Microsoft YaHei"/></a:rPr><a:t>${escapeXml(val)}</a:t></a:r></a:p></a:txBody><a:tcPr marL="91440" marR="91440" marT="50000" marB="50000"><a:solidFill><a:srgbClr val="${bg}"/></a:solidFill></a:tcPr></a:tc>`;
    }).join('');
    return `<a:tr h="${isHeader ? 460000 : 400000}">${tcs}</a:tr>`;
  };

  const allRows = [
    makeRow(opts.headers, true, 0),
    ...opts.rows.slice(0, 10).map((r, i) => makeRow(r, false, i)),
  ].join('');

  return `<p:graphicFrame>
    <p:nvGraphicFramePr><p:cNvPr id="${opts.id}" name="Table ${opts.id}"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>
    <p:xfrm><a:off x="${opts.x}" y="${opts.y}"/><a:ext cx="${opts.cx}" cy="${opts.cy}"/></p:xfrm>
    <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1" bandRow="1"/><a:tblGrid>${gridCols}</a:tblGrid>${allRows}</a:tbl></a:graphicData></a:graphic>
  </p:graphicFrame>`;
}

function buildSingleSlideXml(slide: PptxSlideSpec, index: number, total: number, themeKey: keyof typeof PPTX_THEMES): string {
  const t = PPTX_THEMES[themeKey] || PPTX_THEMES.steel;
  const layout = slide.layout || (index === 0 ? 'cover' : slide.headers?.length ? 'table' : slide.leftBullets?.length ? 'two-column' : 'bullets');
  const shapes: string[] = [];

  if (layout === 'cover') {
    // 顶部色带 + 居中主标题 + 副标题
    shapes.push(
      pptxTextBoxXml({
        id: 2,
        name: 'TopBar',
        x: 0,
        y: 0,
        cx: 12192000,
        cy: 220000,
        paragraphs: [],
        fillHex: t.primary,
      }),
    );
    shapes.push(
      pptxTextBoxXml({
        id: 3,
        name: 'CoverTitle',
        x: 900000,
        y: 2100000,
        cx: 10392000,
        cy: 1600000,
        paragraphs: [{ text: slide.title, fontSize: 40, bold: true, color: t.dark, align: 'ctr' }],
      }),
    );
    if (slide.subtitle) {
      shapes.push(
        pptxTextBoxXml({
          id: 4,
          name: 'CoverSubtitle',
          x: 1400000,
          y: 3800000,
          cx: 9392000,
          cy: 900000,
          paragraphs: [{ text: slide.subtitle, fontSize: 20, color: t.muted, align: 'ctr' }],
        }),
      );
    }
  } else {
    // 顶部标题条
    shapes.push(
      pptxTextBoxXml({
        id: 2,
        name: 'SlideHeader',
        x: 600000,
        y: 360000,
        cx: 10992000,
        cy: 820000,
        paragraphs: [{ text: slide.title, fontSize: 26, bold: true, color: t.dark }],
      }),
    );
    shapes.push(
      pptxTextBoxXml({
        id: 3,
        name: 'Divider',
        x: 600000,
        y: 1180000,
        cx: 10992000,
        cy: 45000,
        paragraphs: [],
        fillHex: t.primary,
      }),
    );

    if (layout === 'two-column') {
      shapes.push(
        pptxTextBoxXml({
          id: 4,
          name: 'LeftCard',
          x: 600000,
          y: 1480000,
          cx: 5300000,
          cy: 4650000,
          fillHex: 'FFFFFF',
          borderHex: t.border,
          paragraphs: [
            { text: slide.leftTitle || '要点 A', fontSize: 19, bold: true, color: t.primary },
            ...(slide.leftBullets || []).map((b) => ({ text: b, fontSize: 15, color: t.body, bullet: true })),
          ],
        }),
      );
      shapes.push(
        pptxTextBoxXml({
          id: 5,
          name: 'RightCard',
          x: 6292000,
          y: 1480000,
          cx: 5300000,
          cy: 4650000,
          fillHex: 'FFFFFF',
          borderHex: t.border,
          paragraphs: [
            { text: slide.rightTitle || '要点 B', fontSize: 19, bold: true, color: t.primary },
            ...(slide.rightBullets || []).map((b) => ({ text: b, fontSize: 15, color: t.body, bullet: true })),
          ],
        }),
      );
    } else if (layout === 'table' && slide.headers?.length) {
      shapes.push(
        pptxTableXml({
          id: 4,
          x: 600000,
          y: 1520000,
          cx: 10992000,
          cy: 4400000,
          headers: slide.headers,
          rows: slide.rows || [],
          primaryHex: t.primary,
        }),
      );
    } else {
      const bullets = slide.bullets?.length
        ? slide.bullets
        : slide.subtitle
          ? [slide.subtitle]
          : ['请在办公工坊中补充本页要点内容'];
      shapes.push(
        pptxTextBoxXml({
          id: 4,
          name: 'MainBody',
          x: 600000,
          y: 1480000,
          cx: 10992000,
          cy: 4650000,
          fillHex: layout === 'summary' ? t.accentBg : 'FFFFFF',
          borderHex: t.border,
          paragraphs: bullets.map((b) => ({ text: b, fontSize: 17, color: t.body, bullet: true })),
        }),
      );
    }

    // 页脚页码
    shapes.push(
      pptxTextBoxXml({
        id: 9,
        name: 'Footer',
        x: 600000,
        y: 6320000,
        cx: 10992000,
        cy: 360000,
        paragraphs: [{ text: `${index + 1} / ${total}`, fontSize: 11, color: t.muted, align: 'r' }],
      }),
    );
  }

  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="${t.bg}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      ${shapes.join('\n')}
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sld>`;
}

export function buildPptxBuffer(spec: PptxDeckSpec): Uint8Array {
  const slides = spec.slides?.length
    ? spec.slides
    : [{ layout: 'cover' as const, title: spec.title || '未命名演示文稿', subtitle: spec.subtitle || '' }];
  const themeKey = spec.theme || 'steel';
  const nowIso = new Date().toISOString();

  const entries: ZipInputEntry[] = [];
  const slideOverrides: string[] = [];
  const notesOverrides: string[] = [];
  const presRels: string[] = [
    '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>',
    '<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps" Target="presProps.xml"/>',
    '<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps" Target="viewProps.xml"/>',
    '<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>',
    '<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles" Target="tableStyles.xml"/>',
  ];
  const sldIdLst: string[] = [];

  slides.forEach((slide, i) => {
    const idx = i + 1;
    const rId = `rId${5 + idx}`;
    slideOverrides.push(
      `<Override PartName="/ppt/slides/slide${idx}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>`,
    );
    presRels.push(
      `<Relationship Id="${rId}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide${idx}.xml"/>`,
    );
    sldIdLst.push(`<p:sldId id="${255 + idx}" r:id="${rId}"/>`);

    entries.push({
      name: `ppt/slides/slide${idx}.xml`,
      content: buildSingleSlideXml(slide, i, slides.length, themeKey),
    });

    const slideRels = [
      '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>',
    ];
    if (slide.notes?.trim()) {
      notesOverrides.push(
        `<Override PartName="/ppt/notesSlides/notesSlide${idx}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>`,
      );
      slideRels.push(
        `<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide${idx}.xml"/>`,
      );
      entries.push({
        name: `ppt/notesSlides/notesSlide${idx}.xml`,
        content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree>
    <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
    <p:grpSpPr/>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Notes"/><p:cNvSpPr txBox="1"/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
      <p:spPr/>
      <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="zh-CN"/><a:t>${escapeXml(slide.notes)}</a:t></a:r></a:p></p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:notes>`,
      });
      entries.push({
        name: `ppt/notesSlides/_rels/notesSlide${idx}.xml.rels`,
        content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide${idx}.xml"/>
</Relationships>`,
      });
    }
    entries.push({
      name: `ppt/slides/_rels/slide${idx}.xml.rels`,
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${slideRels.join('')}</Relationships>`,
    });
  });

  entries.unshift(
    {
      name: '[Content_Types].xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/ppt/presProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presProps+xml"/>
  <Override PartName="/ppt/viewProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml"/>
  <Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
  <Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>
  ${slideOverrides.join('\n  ')}
  ${notesOverrides.join('\n  ')}
</Types>`,
    },
    {
      name: '_rels/.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>
</Relationships>`,
    },
    {
      name: 'docProps/core.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:title>${escapeXml(spec.title || '演示文稿')}</dc:title>
  <dc:creator>${escapeXml(spec.author || 'DevNote Studio')}</dc:creator>
  <dcterms:created xsi:type="dcterms:W3CDTF">${nowIso}</dcterms:created>
</cp:coreProperties>`,
    },
    {
      name: 'docProps/app.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">
  <Application>DevNote Studio Office Engine</Application>
  <Slides>${slides.length}</Slides>
</Properties>`,
    },
    {
      name: 'ppt/presentation.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
  <p:sldIdLst>${sldIdLst.join('')}</p:sldIdLst>
  <p:sldSz cx="12192000" cy="6858000"/>
  <p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>`,
    },
    {
      name: 'ppt/_rels/presentation.xml.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${presRels.join('')}</Relationships>`,
    },
    {
      name: 'ppt/presProps.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentationPr xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>`,
    },
    {
      name: 'ppt/viewProps.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:viewPr xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:normalViewPr/><p:slideViewPr/></p:viewPr>`,
    },
    {
      name: 'ppt/tableStyles.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>`,
    },
    {
      name: 'ppt/slideMasters/slideMaster1.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>`,
    },
    {
      name: 'ppt/slideMasters/_rels/slideMaster1.xml.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>`,
    },
    {
      name: 'ppt/slideLayouts/slideLayout1.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
  <p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>`,
    },
    {
      name: 'ppt/slideLayouts/_rels/slideLayout1.xml.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>`,
    },
    {
      name: 'ppt/theme/theme1.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="DevNote Steel">
  <a:themeElements>
    <a:clrScheme name="Steel">
      <a:dk1><a:srgbClr val="0F172A"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="334155"/></a:dk2><a:lt2><a:srgbClr val="F8FAFC"/></a:lt2>
      <a:accent1><a:srgbClr val="336699"/></a:accent1><a:accent2><a:srgbClr val="0F766E"/></a:accent2>
      <a:accent3><a:srgbClr val="475569"/></a:accent3><a:accent4><a:srgbClr val="0284C7"/></a:accent4>
      <a:accent5><a:srgbClr val="64748B"/></a:accent5><a:accent6><a:srgbClr val="1E293B"/></a:accent6>
      <a:hlink><a:srgbClr val="336699"/></a:hlink><a:folHlink><a:srgbClr val="475569"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="Modern">
      <a:majorFont><a:latin typeface="Microsoft YaHei"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface="Microsoft YaHei"/></a:majorFont>
      <a:minorFont><a:latin typeface="Microsoft YaHei"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface="Microsoft YaHei"/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="Basic"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>
  </a:themeElements>
</a:theme>`,
    },
  );

  return createZipBuffer(entries);
}

// ============================================================================
// 2. 真实 .docx 生成器 (OpenXML WordprocessingML)
// ============================================================================

function docxParagraphXml(text: string, opts?: { style?: string; bold?: boolean; color?: string; sz?: number; shdFill?: string; leftBorder?: string }): string {
  const pStyle = opts?.style ? `<w:pStyle w:val="${opts.style}"/>` : '';
  const shd = opts?.shdFill ? `<w:shd w:val="clear" w:color="auto" w:fill="${opts.shdFill}"/>` : '';
  const pBdr = opts?.leftBorder
    ? `<w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="${opts.leftBorder}"/></w:pBdr>`
    : '';
  const rPr = [
    '<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Microsoft YaHei"/>',
    opts?.bold ? '<w:b/>' : '',
    opts?.color ? `<w:color w:val="${opts.color}"/>` : '',
    opts?.sz ? `<w:sz w:val="${opts.sz}"/><w:szCs w:val="${opts.sz}"/>` : '',
  ].join('');
  return `<w:p><w:pPr>${pStyle}${shd}${pBdr}<w:spacing w:after="140" w:line="300" w:lineRule="auto"/></w:pPr><w:r><w:rPr>${rPr}</w:rPr><w:t xml:space="preserve">${escapeXml(text)}</w:t></w:r></w:p>`;
}

function docxTableXml(headers: string[], rows: string[][]): string {
  const colCount = Math.max(headers.length, ...rows.map((r) => r.length), 1);
  const makeRow = (cells: string[], isHeader: boolean) => {
    const tcs = Array.from({ length: colCount }, (_, i) => {
      const val = cells[i] ?? '';
      const fill = isHeader ? '336699' : 'FFFFFF';
      const color = isHeader ? 'FFFFFF' : '1E293B';
      return `<w:tc><w:tcPr><w:shd w:val="clear" w:color="auto" w:fill="${fill}"/><w:tcMar><w:top w:w="90" w:type="dxa"/><w:bottom w:w="90" w:type="dxa"/><w:left w:w="130" w:type="dxa"/><w:right w:w="130" w:type="dxa"/></w:tcMar></w:tcPr>${docxParagraphXml(val, { bold: isHeader, color, sz: 20 })}</w:tc>`;
    }).join('');
    return `<w:tr>${tcs}</w:tr>`;
  };
  return `<w:tbl>
    <w:tblPr>
      <w:tblW w:w="9000" w:type="dxa"/>
      <w:tblBorders>
        <w:top w:val="single" w:sz="4" w:color="CBD5E1"/>
        <w:left w:val="single" w:sz="4" w:color="CBD5E1"/>
        <w:bottom w:val="single" w:sz="4" w:color="CBD5E1"/>
        <w:right w:val="single" w:sz="4" w:color="CBD5E1"/>
        <w:insideH w:val="single" w:sz="4" w:color="E2E8F0"/>
        <w:insideV w:val="single" w:sz="4" w:color="E2E8F0"/>
      </w:tblBorders>
    </w:tblPr>
    ${makeRow(headers, true)}
    ${rows.map((r) => makeRow(r, false)).join('')}
  </w:tbl>`;
}

export function buildDocxBuffer(spec: DocxDocumentSpec): Uint8Array {
  const nowIso = new Date().toISOString();
  const bodyParts: string[] = [];

  if (spec.title) {
    bodyParts.push(docxParagraphXml(spec.title, { style: 'Title', bold: true, color: '0F172A', sz: 44 }));
  }
  if (spec.subtitle) {
    bodyParts.push(docxParagraphXml(spec.subtitle, { color: '64748B', sz: 22 }));
  }

  for (const block of spec.blocks || []) {
    if (block.type === 'heading') {
      const lvl = block.level || 1;
      const sz = lvl === 1 ? 32 : lvl === 2 ? 26 : 22;
      bodyParts.push(docxParagraphXml(block.text, { style: `Heading${lvl}`, bold: true, color: '336699', sz }));
    } else if (block.type === 'paragraph') {
      bodyParts.push(docxParagraphXml(block.text, { color: '1E293B', sz: 22 }));
    } else if (block.type === 'bullets') {
      for (const item of block.items || []) {
        bodyParts.push(docxParagraphXml(`•  ${item}`, { color: '1E293B', sz: 22 }));
      }
    } else if (block.type === 'callout') {
      const label = block.title ? `【${block.title}】${block.text}` : block.text;
      bodyParts.push(docxParagraphXml(label, { color: '1E293B', sz: 21, shdFill: 'F1F5F9', leftBorder: '336699' }));
    } else if (block.type === 'table') {
      bodyParts.push(docxTableXml(block.headers || [], block.rows || []));
    }
  }

  const documentXml = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    ${bodyParts.join('\n    ')}
    <w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
  </w:body>
</w:document>`;

  const stylesXml = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:rPr><w:b/><w:sz w:val="44"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:b/><w:color w:val="336699"/><w:sz w:val="32"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:rPr><w:b/><w:color w:val="1E293B"/><w:sz w:val="26"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:rPr><w:b/><w:color w:val="334155"/><w:sz w:val="22"/></w:rPr></w:style>
</w:styles>`;

  return createZipBuffer([
    {
      name: '[Content_Types].xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>`,
    },
    {
      name: '_rels/.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>`,
    },
    {
      name: 'docProps/core.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:title>${escapeXml(spec.title || 'Word 文档')}</dc:title>
  <dc:creator>${escapeXml(spec.author || 'DevNote Studio')}</dc:creator>
  <dcterms:created xsi:type="dcterms:W3CDTF">${nowIso}</dcterms:created>
</cp:coreProperties>`,
    },
    {
      name: 'word/_rels/document.xml.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>`,
    },
    { name: 'word/styles.xml', content: stylesXml },
    { name: 'word/document.xml', content: documentXml },
  ]);
}

// ============================================================================
// 3. 真实 .xlsx 生成器 (OpenXML SpreadsheetML，支持多 Sheet + 真公式 + 冻结首行)
// ============================================================================

function colIndexToLetters(colZeroBased: number): string {
  let n = colZeroBased + 1;
  let letters = '';
  while (n > 0) {
    const rem = (n - 1) % 26;
    letters = String.fromCharCode(65 + rem) + letters;
    n = Math.floor((n - 1) / 26);
  }
  return letters;
}

function sanitizeSheetName(name: string, fallbackIndex: number): string {
  const cleaned = (name || `Sheet${fallbackIndex}`).replace(/[\\/?*[\]:]/g, '_').trim();
  return (cleaned || `Sheet${fallbackIndex}`).slice(0, 31);
}

function buildWorksheetXml(sheet: XlsxSheetSpec): string {
  const colCount = Math.max(sheet.headers.length, ...sheet.rows.map((r) => r.length), 1);
  const colsXml = Array.from({ length: colCount }, (_, ci) => {
    const maxLen = Math.max(
      String(sheet.headers[ci] ?? '').length,
      ...sheet.rows.map((r) => String(r[ci] ?? '').length),
      8,
    );
    const width = Math.min(Math.max(maxLen * 1.6 + 4, 12), 48);
    return `<col min="${ci + 1}" max="${ci + 1}" width="${width.toFixed(1)}" customWidth="1"/>`;
  }).join('');

  const sheetViewsXml =
    sheet.freezeHeader !== false
      ? '<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>'
      : '<sheetViews><sheetView workbookViewId="0"/></sheetViews>';

  const rowsXml: string[] = [];

  // Header row (Row 1)
  if (sheet.headers.length) {
    const hCells = sheet.headers
      .map((h, ci) => `<c r="${colIndexToLetters(ci)}1" t="inlineStr" s="1"><is><t>${escapeXml(h)}</t></is></c>`)
      .join('');
    rowsXml.push(`<row r="1" ht="24" customHeight="1">${hCells}</row>`);
  }

  // Data rows
  const startRow = sheet.headers.length ? 2 : 1;
  sheet.rows.forEach((row, ri) => {
    const rNum = startRow + ri;
    const cellsXml = row
      .map((val, ci) => {
        const ref = `${colIndexToLetters(ci)}${rNum}`;
        if (val === null || val === undefined || val === '') {
          return `<c r="${ref}" s="2"/>`;
        }
        if (typeof val === 'number' && Number.isFinite(val)) {
          return `<c r="${ref}" s="2"><v>${val}</v></c>`;
        }
        if (typeof val === 'boolean') {
          return `<c r="${ref}" t="b" s="2"><v>${val ? 1 : 0}</v></c>`;
        }
        const strVal = String(val);
        if (strVal.startsWith('=') && strVal.length > 1) {
          return `<c r="${ref}" s="3"><f>${escapeXml(strVal.slice(1))}</f></c>`;
        }
        return `<c r="${ref}" t="inlineStr" s="2"><is><t>${escapeXml(strVal)}</t></is></c>`;
      })
      .join('');
    rowsXml.push(`<row r="${rNum}">${cellsXml}</row>`);
  });

  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  ${sheetViewsXml}
  <cols>${colsXml}</cols>
  <sheetData>${rowsXml.join('')}</sheetData>
</worksheet>`;
}

export function buildXlsxBuffer(spec: XlsxWorkbookSpec): Uint8Array {
  const sheets = spec.sheets?.length
    ? spec.sheets
    : [{ name: 'Sheet1', headers: ['列1', '列2'], rows: [] }];

  const sheetOverrides: string[] = [];
  const wbRels: string[] = [
    '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>',
  ];
  const sheetsTags: string[] = [];
  const entries: ZipInputEntry[] = [];

  sheets.forEach((sheet, i) => {
    const idx = i + 1;
    const rId = `rId${idx + 1}`;
    const safeName = sanitizeSheetName(sheet.name, idx);
    sheetOverrides.push(
      `<Override PartName="/xl/worksheets/sheet${idx}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>`,
    );
    wbRels.push(
      `<Relationship Id="${rId}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet${idx}.xml"/>`,
    );
    sheetsTags.push(`<sheet name="${escapeXml(safeName)}" sheetId="${idx}" r:id="${rId}"/>`);
    entries.push({
      name: `xl/worksheets/sheet${idx}.xml`,
      content: buildWorksheetXml(sheet),
    });
  });

  const stylesXml = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="3">
    <font><sz val="11"/><color rgb="FF1E293B"/><name val="Microsoft YaHei"/></font>
    <font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Microsoft YaHei"/></font>
    <font><b/><sz val="11"/><color rgb="FF0F172A"/><name val="Microsoft YaHei"/></font>
  </fonts>
  <fills count="3">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF336699"/><bgColor indexed="64"/></patternFill></fill>
  </fills>
  <borders count="2">
    <border><left/><right/><top/><bottom/><diagonal/></border>
    <border>
      <left style="thin"><color rgb="FFE2E8F0"/></left>
      <right style="thin"><color rgb="FFE2E8F0"/></right>
      <top style="thin"><color rgb="FFE2E8F0"/></top>
      <bottom style="thin"><color rgb="FFE2E8F0"/></bottom>
      <diagonal/>
    </border>
  </borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="4">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
    <xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>
    <xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>
    <xf numFmtId="0" fontId="2" fillId="0" borderId="1" xfId="0" applyFont="1" applyBorder="1"/>
  </cellXfs>
</styleSheet>`;

  entries.unshift(
    {
      name: '[Content_Types].xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  ${sheetOverrides.join('\n  ')}
</Types>`,
    },
    {
      name: '_rels/.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>`,
    },
    {
      name: 'xl/workbook.xml',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>${sheetsTags.join('')}</sheets>
</workbook>`,
    },
    {
      name: 'xl/_rels/workbook.xml.rels',
      content: `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${wbRels.join('')}</Relationships>`,
    },
    { name: 'xl/styles.xml', content: stylesXml },
  );

  return createZipBuffer(entries);
}

// ============================================================================
// 4. 真实办公文档解析器（.pptx / .docx / .xlsx / .csv）
// ============================================================================

export function parseCsvText(csvRaw: string): string[][] {
  const text = csvRaw.replace(/^\uFEFF/, '');
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let inQuotes = false;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          cell += '"';
          i += 1;
        } else {
          inQuotes = false;
        }
      } else {
        cell += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ',') {
      row.push(cell);
      cell = '';
    } else if (ch === '\r') {
      if (text[i + 1] === '\n') i += 1;
      row.push(cell);
      if (row.some((c) => c.length > 0)) rows.push(row);
      row = [];
      cell = '';
    } else if (ch === '\n') {
      row.push(cell);
      if (row.some((c) => c.length > 0)) rows.push(row);
      row = [];
      cell = '';
    } else {
      cell += ch;
    }
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    if (row.some((c) => c.length > 0)) rows.push(row);
  }
  return rows;
}

function extractXmlTagTexts(xml: string, tagName: string): string[] {
  const re = new RegExp(`<${tagName}[^>]*>([\\s\\S]*?)<\\/${tagName}>`, 'g');
  const results: string[] = [];
  let m: RegExpExecArray | null;
  while ((m = re.exec(xml)) !== null) {
    const t = unescapeXml(m[1]).trim();
    if (t) results.push(t);
  }
  return results;
}

function colRefToIndex(ref: string): number {
  const letters = ref.replace(/[^A-Za-z]/g, '').toUpperCase();
  let idx = 0;
  for (let i = 0; i < letters.length; i++) {
    idx = idx * 26 + (letters.charCodeAt(i) - 64);
  }
  return Math.max(0, idx - 1);
}

function unescapePdfLiteralString(raw: string): string {
  return raw
    .replace(/\\([()\\])/g, '$1')
    .replace(/\\n/g, '\n')
    .replace(/\\r/g, '\r')
    .replace(/\\t/g, '\t')
    .replace(/\\([0-7]{1,3})/g, (_, oct) => String.fromCharCode(parseInt(oct, 8)));
}

function extractPdfTextInBrowser(bytes: Uint8Array): string[] {
  let latin1 = '';
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    latin1 += String.fromCharCode(...bytes.subarray(i, Math.min(i + chunkSize, bytes.length)));
  }

  const extracted: string[] = [];
  // 1) 提取 PDF 文本算子 (...) Tj 与 [...] TJ
  const tjRe = /\(((?:\\.|[^\\()])*)\)\s*Tj\b/g;
  let m: RegExpExecArray | null;
  while ((m = tjRe.exec(latin1)) !== null) {
    const text = unescapePdfLiteralString(m[1]).replace(/[\x00-\x08\x0B\x0C\x0E-\x1F]/g, '').trim();
    if (text) extracted.push(text);
  }

  const tjArrayRe = /\[([\s\S]*?)\]\s*TJ\b/g;
  while ((m = tjArrayRe.exec(latin1)) !== null) {
    const inner = m[1];
    const parts: string[] = [];
    const litRe = /\(((?:\\.|[^\\()])*)\)/g;
    let lm: RegExpExecArray | null;
    while ((lm = litRe.exec(inner)) !== null) {
      parts.push(unescapePdfLiteralString(lm[1]));
    }
    const joined = parts.join('').replace(/[\x00-\x08\x0B\x0C\x0E-\x1F]/g, '').trim();
    if (joined) extracted.push(joined);
  }

  return extracted;
}

export async function parseOfficeBuffer(fileName: string, bytes: Uint8Array): Promise<ParsedOfficeDocument> {
  if (!bytes || bytes.length === 0) {
    throw new Error('文件内容为空，无法解析');
  }
  if (bytes.length > MAX_OFFICE_FILE_BYTES) {
    throw new Error(`文件超过 25MB 限制（当前 ${(bytes.length / 1024 / 1024).toFixed(1)}MB）`);
  }

  const lower = fileName.toLowerCase();
  if (lower.endsWith('.csv')) {
    const matrix = parseCsvText(decoder.decode(bytes));
    const headers = matrix[0] || [];
    const rows = matrix.slice(1);
    const mdLines = [
      `# ${fileName}`,
      headers.length ? `| ${headers.join(' | ')} |` : '',
      headers.length ? `| ${headers.map(() => '---').join(' | ')} |` : '',
      ...rows.slice(0, 200).map((r) => `| ${r.join(' | ')} |`),
    ].filter(Boolean);
    const md = mdLines.join('\n');
    return {
      fileName,
      kind: 'csv',
      format: 'csv',
      plainText: md,
      markdown: md,
      summary: `CSV 表格：${headers.length} 列 × ${rows.length} 行数据`,
      slides: [],
      sheets: [{ name: fileName.replace(/\.csv$/i, '') || 'Sheet1', headers, rows }],
      paragraphs: [],
    };
  }

  if (lower.endsWith('.pdf')) {
    const paragraphs = extractPdfTextInBrowser(bytes);
    if (paragraphs.length > 0) {
      const plainText = paragraphs.join('\n\n');
      const markdown = `# ${fileName}\n\n${plainText}`;
      return {
        fileName,
        kind: 'pdf',
        format: 'pdf',
        plainText,
        markdown,
        summary: `PDF 文档（浏览器轻量解析）：共提取 ${paragraphs.length} 段可读文本`,
        slides: [],
        sheets: [],
        paragraphs,
      };
    }
    const fallbackText =
      `未能从《${fileName}》直接提取明文文本（可能是扫描件、加密或压缩字体流 PDF）。` +
      '建议在 DevNote Studio 桌面端（Tauri 本地 PDF 解析引擎）中打开此文件，或先导出为纯文本/Markdown 后再导入。';
    return {
      fileName,
      kind: 'pdf',
      format: 'pdf',
      plainText: fallbackText,
      markdown: `# ${fileName}\n\n> ${fallbackText}`,
      summary: 'PDF 文档（未检测到明文文本流，建议使用桌面端解析）',
      slides: [],
      sheets: [],
      paragraphs: [fallbackText],
    };
  }

  const entries = await readZipEntries(bytes);

  if (lower.endsWith('.pptx')) {
    const slideFiles = Array.from(entries.keys())
      .filter((k) => /^ppt\/slides\/slide\d+\.xml$/i.test(k))
      .sort((a, b) => {
        const na = parseInt(a.match(/slide(\d+)\.xml/i)?.[1] || '0', 10);
        const nb = parseInt(b.match(/slide(\d+)\.xml/i)?.[1] || '0', 10);
        return na - nb;
      });
    if (!slideFiles.length) {
      throw new Error('PPTX 归档中未找到任何幻灯片（ppt/slides/slide*.xml）');
    }

    const slides: ParsedOfficeSlide[] = slideFiles.map((sf, idx) => {
      const xml = decoder.decode(entries.get(sf)!);
      const pRe = /<a:p\b[^>]*>([\s\S]*?)<\/a:p>/g;
      const lines: string[] = [];
      let pm: RegExpExecArray | null;
      while ((pm = pRe.exec(xml)) !== null) {
        const texts = extractXmlTagTexts(pm[1], 'a:t');
        const line = texts.join('').trim();
        if (line && !/^\d+\s*\/\s*\d+$/.test(line)) {
          lines.push(line);
        }
      }
      const slideNo = parseInt(sf.match(/slide(\d+)\.xml/i)?.[1] || String(idx + 1), 10);
      const notesEntry = entries.get(`ppt/notesSlides/notesSlide${slideNo}.xml`);
      const notes = notesEntry ? extractXmlTagTexts(decoder.decode(notesEntry), 'a:t').join(' ').trim() : undefined;
      return {
        index: idx + 1,
        title: lines[0] || `第 ${idx + 1} 页`,
        lines: lines.slice(1),
        ...(notes ? { notes } : {}),
      };
    });

    const plainText = slides
      .map((s) => {
        const body = s.lines.map((l) => `- ${l}`).join('\n');
        const noteLine = s.notes ? `\n> 备注：${s.notes}` : '';
        return `## 第 ${s.index} 页：${s.title}${body ? `\n${body}` : ''}${noteLine}`;
      })
      .join('\n\n');

    return {
      fileName,
      kind: 'pptx',
      plainText,
      summary: `PPT 演示文稿：共 ${slides.length} 页`,
      slides,
      sheets: [],
      paragraphs: slides.flatMap((s) => [s.title, ...s.lines]),
    };
  }

  if (lower.endsWith('.docx')) {
    const docBytes = entries.get('word/document.xml');
    if (!docBytes) {
      throw new Error('DOCX 归档中缺少 word/document.xml，文件可能已损坏');
    }
    const xml = decoder.decode(docBytes);
    const pRe = /<w:p\b[^>]*>([\s\S]*?)<\/w:p>/g;
    const paragraphs: string[] = [];
    let pm: RegExpExecArray | null;
    while ((pm = pRe.exec(xml)) !== null) {
      const texts = extractXmlTagTexts(pm[1], 'w:t');
      const line = texts.join('').trim();
      if (line) paragraphs.push(line);
    }
    return {
      fileName,
      kind: 'docx',
      plainText: paragraphs.join('\n\n'),
      summary: `Word 文档：共提取 ${paragraphs.length} 段内容`,
      slides: [],
      sheets: [],
      paragraphs,
    };
  }

  if (lower.endsWith('.xlsx')) {
    // 读取 sharedStrings（如果存在）
    const sharedStrings: string[] = [];
    const ssBytes = entries.get('xl/sharedStrings.xml');
    if (ssBytes) {
      const ssXml = decoder.decode(ssBytes);
      const siRe = /<si\b[^>]*>([\s\S]*?)<\/si>/g;
      let sm: RegExpExecArray | null;
      while ((sm = siRe.exec(ssXml)) !== null) {
        sharedStrings.push(extractXmlTagTexts(sm[1], 't').join(''));
      }
    }

    // 读取 workbook.xml 获取 sheet 名称顺序
    const sheetNames: string[] = [];
    const wbBytes = entries.get('xl/workbook.xml');
    if (wbBytes) {
      const wbXml = decoder.decode(wbBytes);
      const shRe = /<sheet\b[^>]*name="([^"]+)"[^>]*>/g;
      let shm: RegExpExecArray | null;
      while ((shm = shRe.exec(wbXml)) !== null) {
        sheetNames.push(unescapeXml(shm[1]));
      }
    }

    const sheetFiles = Array.from(entries.keys())
      .filter((k) => /^xl\/worksheets\/sheet\d+\.xml$/i.test(k))
      .sort((a, b) => {
        const na = parseInt(a.match(/sheet(\d+)\.xml/i)?.[1] || '0', 10);
        const nb = parseInt(b.match(/sheet(\d+)\.xml/i)?.[1] || '0', 10);
        return na - nb;
      });
    if (!sheetFiles.length) {
      throw new Error('XLSX 归档中未找到任何工作表（xl/worksheets/sheet*.xml）');
    }

    const sheets: ParsedOfficeSheet[] = sheetFiles.map((sf, idx) => {
      const xml = decoder.decode(entries.get(sf)!);
      const rowRe = /<row\b[^>]*>([\s\S]*?)<\/row>/g;
      const matrix: string[][] = [];
      let rm: RegExpExecArray | null;
      while ((rm = rowRe.exec(xml)) !== null) {
        const rowCells: string[] = [];
        const cellRe = /<c\b([^>]*)>([\s\S]*?)<\/c>/g;
        let cm: RegExpExecArray | null;
        while ((cm = cellRe.exec(rm[1])) !== null) {
          const attrs = cm[1];
          const inner = cm[2];
          const refMatch = attrs.match(/\br="([A-Z]+\d+)"/i);
          const typeMatch = attrs.match(/\bt="([^"]+)"/i);
          const colIdx = refMatch ? colRefToIndex(refMatch[1]) : rowCells.length;
          const cellType = typeMatch ? typeMatch[1] : '';

          let val = '';
          const fMatch = inner.match(/<f[^>]*>([\s\S]*?)<\/f>/);
          if (fMatch) {
            val = `=${unescapeXml(fMatch[1]).trim()}`;
          } else if (cellType === 'inlineStr') {
            val = extractXmlTagTexts(inner, 't').join('');
          } else if (cellType === 's') {
            const vMatch = inner.match(/<v>(\d+)<\/v>/);
            const ssIdx = vMatch ? parseInt(vMatch[1], 10) : -1;
            val = ssIdx >= 0 && ssIdx < sharedStrings.length ? sharedStrings[ssIdx] : '';
          } else {
            const vMatch = inner.match(/<v>([\s\S]*?)<\/v>/);
            val = vMatch ? unescapeXml(vMatch[1]).trim() : '';
          }
          while (rowCells.length <= colIdx) rowCells.push('');
          rowCells[colIdx] = val;
        }
        if (rowCells.some((c) => c.length > 0)) {
          matrix.push(rowCells);
        }
      }
      return {
        name: sheetNames[idx] || `Sheet${idx + 1}`,
        headers: matrix[0] || [],
        rows: matrix.slice(1),
      };
    });

    const plainText = sheets
      .map((s) => {
        const lines = [
          `## 工作表：${s.name}`,
          s.headers.length ? `| ${s.headers.join(' | ')} |` : '',
          s.headers.length ? `| ${s.headers.map(() => '---').join(' | ')} |` : '',
          ...s.rows.slice(0, 120).map((r) => `| ${r.join(' | ')} |`),
        ].filter(Boolean);
        return lines.join('\n');
      })
      .join('\n\n');

    return {
      fileName,
      kind: 'xlsx',
      plainText,
      summary: `Excel 工作簿：共 ${sheets.length} 个工作表（${sheets.map((s) => s.name).join('、')}）`,
      slides: [],
      sheets,
      paragraphs: [],
    };
  }

  throw new Error(`暂不支持直接解析此办公格式：${fileName}`);
}

// ============================================================================
// 5. AI 办公蓝图提取与生成/加工提示词构造
// ============================================================================

export function extractOfficeBlueprintsFromMarkdown(markdown: string): OfficeBlueprint[] {
  if (!markdown) return [];
  const results: OfficeBlueprint[] = [];
  const re = /```office-(pptx|docx|xlsx)\s*\n([\s\S]*?)```/gi;
  let m: RegExpExecArray | null;
  while ((m = re.exec(markdown)) !== null) {
    const kind = m[1].toLowerCase() as 'pptx' | 'docx' | 'xlsx';
    const rawJson = m[2].trim();
    try {
      const parsed = JSON.parse(rawJson);
      if (kind === 'pptx' && parsed && Array.isArray(parsed.slides)) {
        results.push({ kind: 'pptx', title: String(parsed.title || 'AI 生成演示文稿'), spec: parsed as PptxDeckSpec });
      } else if (kind === 'docx' && parsed && Array.isArray(parsed.blocks)) {
        results.push({ kind: 'docx', title: String(parsed.title || 'AI 生成 Word 文档'), spec: parsed as DocxDocumentSpec });
      } else if (kind === 'xlsx' && parsed && Array.isArray(parsed.sheets)) {
        results.push({ kind: 'xlsx', title: String(parsed.title || 'AI 生成 Excel 表格'), spec: parsed as XlsxWorkbookSpec });
      }
    } catch {
      // 忽略尚未闭合或非合法 JSON 的蓝图块
    }
  }
  return results;
}

export function buildOfficeGenerationPrompt(kind: 'pptx' | 'docx' | 'xlsx', topic: string, extraInstructions = ''): string {
  if (kind === 'pptx') {
    return `请为主题「${topic}」生成一份专业、结构清晰的演示文稿蓝图。${extraInstructions ? `\n补充要求：${extraInstructions}` : ''}
请严格输出一个 \`\`\`office-pptx JSON 代码块（确保合法 JSON，无注释），结构如下：
\`\`\`office-pptx
{
  "title": "演示主标题",
  "subtitle": "副标题",
  "theme": "steel",
  "slides": [
    { "layout": "cover", "title": "主标题", "subtitle": "副标题", "notes": "演讲者备注" },
    { "layout": "bullets", "title": "章节标题", "bullets": ["要点1", "要点2", "要点3"], "notes": "备注" },
    { "layout": "two-column", "title": "对比页", "leftTitle": "左列", "leftBullets": ["A"], "rightTitle": "右列", "rightBullets": ["B"] },
    { "layout": "table", "title": "核心数据", "headers": ["指标", "数值", "说明"], "rows": [["Q4", "120%", "达标"]] },
    { "layout": "summary", "title": "总结与行动项", "bullets": ["下一步 1", "下一步 2"] }
  ]
}
\`\`\``;
  }
  if (kind === 'docx') {
    return `请为主题「${topic}」撰写一份排版规范的 Word 文档蓝图。${extraInstructions ? `\n补充要求：${extraInstructions}` : ''}
请严格输出一个 \`\`\`office-docx JSON 代码块（确保合法 JSON，无注释），结构如下：
\`\`\`office-docx
{
  "title": "文档主标题",
  "subtitle": "副标题或日期",
  "blocks": [
    { "type": "heading", "level": 1, "text": "一、背景与目标" },
    { "type": "paragraph", "text": "正文段落..." },
    { "type": "bullets", "items": ["要点1", "要点2"] },
    { "type": "callout", "title": "核心提示", "text": "重点说明..." },
    { "type": "table", "headers": ["模块", "说明", "状态"], "rows": [["核心引擎", "纯本地执行", "已完成"]] }
  ]
}
\`\`\``;
  }
  return `请为主题「${topic}」设计一份结构化 Excel 工作簿蓝图（支持多工作表与真实 Excel 公式如 =SUM(B2:B5)、=AVERAGE(...)）。${extraInstructions ? `\n补充要求：${extraInstructions}` : ''}
请严格输出一个 \`\`\`office-xlsx JSON 代码块（确保合法 JSON，无注释），结构如下：
\`\`\`office-xlsx
{
  "title": "工作簿名称",
  "sheets": [
    {
      "name": "主表",
      "headers": ["项目", "数值", "备注"],
      "rows": [
        ["条目A", 100, "说明"],
        ["条目B", 200, "说明"],
        ["合计", "=SUM(B2:B3)", "自动公式汇总"]
      ],
      "freezeHeader": true
    }
  ]
}
\`\`\``;
}

export type OfficeTransformAction =
  | 'summarize'
  | 'rewrite'
  | 'translate_en'
  | 'to_pptx'
  | 'to_docx'
  | 'to_xlsx_formulas';

export function buildOfficeTransformPrompt(
  doc: ParsedOfficeDocument,
  action: OfficeTransformAction,
  customInstruction = '',
): string {
  const excerpt = doc.plainText.slice(0, 14000);
  const baseHeader = `以下是已解析的本地办公文档《${doc.fileName}》（${doc.summary}）：\n\n${excerpt}\n\n`;
  if (action === 'summarize') {
    return `${baseHeader}请提炼这份文档的核心摘要、关键数据结论与待办行动项，输出清晰的 Markdown 报告。${customInstruction ? `\n附加要求：${customInstruction}` : ''}`;
  }
  if (action === 'rewrite') {
    return `${baseHeader}${buildOfficeGenerationPrompt('docx', `${doc.fileName}（精修改写版）`, `请在不丢失核心事实的前提下润色、优化结构并补齐缺失小结。${customInstruction}`)}`;
  }
  if (action === 'translate_en') {
    return `${baseHeader}${buildOfficeGenerationPrompt('docx', `${doc.fileName} (English Edition)`, `请将上述文档专业翻译为地道英文商务/技术文档。${customInstruction}`)}`;
  }
  if (action === 'to_pptx') {
    return `${baseHeader}${buildOfficeGenerationPrompt('pptx', `${doc.fileName} 汇报 PPT`, `请将上述文档提炼为 6-10 页结构化演示文稿，合理使用封面、要点、双栏对比、表格与总结页。${customInstruction}`)}`;
  }
  if (action === 'to_docx') {
    return `${baseHeader}${buildOfficeGenerationPrompt('docx', `${doc.fileName} 完整方案文档`, `请将上述内容扩写整理为排版规范的 Word 正式报告文档。${customInstruction}`)}`;
  }
  return `${baseHeader}${buildOfficeGenerationPrompt('xlsx', `${doc.fileName} 结构化分析表`, `请将上述文档/表格数据清洗规范化，补充汇总行与真实 Excel 公式（如 =SUM(...) / =AVERAGE(...)）。${customInstruction}`)}`;
}
