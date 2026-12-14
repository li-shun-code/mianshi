export interface ResumeContent {
  basicInfo: {
    name: string;
    title: string;
    yearsOfExp: string;
    location: string;
    phone: string;
    email: string;
    website: string;
  };
  summary: string;
  skillGroups: Array<{ category: string; items: string[] }>;
  workExperiences: Array<{ company: string; role: string; period: string; highlights: string[] }>;
  projectExperiences: Array<{
    name: string;
    role: string;
    period: string;
    techStack: string;
    projectDir?: string;
    description: string;
    highlights: string[];
  }>;
  educations: Array<{ school: string; major: string; degree: string; period: string; honors: string }>;
  certifications: string[];
}

function esc(s: string | undefined): string {
  return (s || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export function resumeToPlainText(c: ResumeContent): string {
  const b = c.basicInfo || ({} as ResumeContent['basicInfo']);
  const lines: string[] = [
    `# ${b.name || '候选人'} - ${b.title || ''}`,
    `${b.yearsOfExp || ''} | ${b.location || ''} | ${b.phone || ''} | ${b.email || ''}`,
    '',
    '## 个人简介',
    c.summary || '',
    '',
    '## 专业技能',
    ...(c.skillGroups || []).map((g) => `- **${g.category}**：${(g.items || []).join('、')}`),
    '',
    '## 工作经历',
    ...(c.workExperiences || []).flatMap((w) => [
      `### ${w.company} · ${w.role} (${w.period})`,
      ...(w.highlights || []).map((h) => `- ${h}`),
    ]),
    '',
    '## 项目经历',
    ...(c.projectExperiences || []).flatMap((p) => [
      `### ${p.name} · ${p.role} (${p.period})`,
      p.techStack ? `技术栈：${p.techStack}` : '',
      p.description || '',
      ...(p.highlights || []).map((h) => `- ${h}`),
    ]),
    '',
    '## 教育背景',
    ...(c.educations || []).map((e) => `- ${e.school} · ${e.major} (${e.degree}, ${e.period}) ${e.honors || ''}`),
  ];
  return lines.filter((l) => l !== undefined).join('\n');
}

export function renderResumeHtml(c: ResumeContent, templateCode: string, themeColor = '#2563eb'): string {
  const color = /^#[0-9a-fA-F]{6}$/.test(themeColor) ? themeColor : '#2563eb';
  const b = c.basicInfo || ({} as ResumeContent['basicInfo']);
  const metaParts = [b.yearsOfExp, b.location, b.phone, b.email, b.website].filter(Boolean).map(esc);

  const workHtml = (c.workExperiences || [])
    .map(
      (w) => `
      <div class="item">
        <div class="item-head"><strong>${esc(w.company)}</strong><span class="role">${esc(w.role)}</span><span class="period">${esc(w.period)}</span></div>
        <ul>${(w.highlights || []).filter(Boolean).map((h) => `<li>${esc(h)}</li>`).join('')}</ul>
      </div>`,
    )
    .join('');

  const projHtml = (c.projectExperiences || [])
    .map(
      (p) => `
      <div class="item">
        <div class="item-head"><strong>${esc(p.name)}</strong><span class="role">${esc(p.role)}</span><span class="period">${esc(p.period)}</span></div>
        ${p.techStack ? `<div class="tech">技术栈：${esc(p.techStack)}</div>` : ''}
        ${p.description ? `<div class="desc">${esc(p.description)}</div>` : ''}
        <ul>${(p.highlights || []).filter(Boolean).map((h) => `<li>${esc(h)}</li>`).join('')}</ul>
      </div>`,
    )
    .join('');

  const skillHtml = (c.skillGroups || [])
    .map(
      (g) => `<div class="skill-row"><span class="skill-cat">${esc(g.category)}</span><span>${(g.items || []).map((i) => `<span class="tag">${esc(i)}</span>`).join('')}</span></div>`,
    )
    .join('');

  const eduHtml = (c.educations || [])
    .map(
      (e) => `<div class="item-head"><strong>${esc(e.school)}</strong><span class="role">${esc(e.major)} · ${esc(e.degree)}</span><span class="period">${esc(e.period)}</span></div>${e.honors ? `<div class="desc">${esc(e.honors)}</div>` : ''}`,
    )
    .join('');

  const certHtml = (c.certifications || []).filter(Boolean).map((x) => `<span class="tag">${esc(x)}</span>`).join('');

  if (templateCode === 'executive-two-col') {
    return `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><style>
      *{box-sizing:border-box;margin:0;padding:0}
      body{font-family:-apple-system,'PingFang SC','Microsoft YaHei',sans-serif;color:#1e293b;background:#fff;font-size:12.5px;line-height:1.6}
      .page{display:flex;min-height:1120px}
      .side{width:30%;background:${color};color:#fff;padding:34px 22px}
      .side h1{font-size:24px;font-weight:800;letter-spacing:1px}
      .side .subtitle{font-size:12.5px;opacity:.92;margin-top:4px;margin-bottom:20px}
      .side h3{font-size:12px;text-transform:uppercase;letter-spacing:1px;border-bottom:1px solid rgba(255,255,255,.3);padding-bottom:5px;margin:18px 0 10px}
      .side p,.side li{font-size:11.5px;opacity:.92;margin-bottom:5px;list-style:none}
      .side .tag{display:inline-block;background:rgba(255,255,255,.18);padding:2px 7px;border-radius:4px;font-size:11px;margin:2px 4px 2px 0}
      .main{width:70%;padding:34px 32px}
      h2{font-size:14px;color:${color};border-bottom:2px solid ${color};padding-bottom:4px;margin:18px 0 10px;font-weight:700}
      h2:first-child{margin-top:0}
      .item{margin-bottom:13px;padding-left:10px;border-left:2px solid #dbeafe}
      .item-head{display:flex;align-items:baseline;gap:8px;flex-wrap:wrap;margin-bottom:4px}
      .role{color:${color};font-weight:600;font-size:12px}
      .period{margin-left:auto;color:#64748b;font-size:11.5px}
      .tech{font-size:11.5px;color:#0369a1;margin-bottom:3px;font-weight:500}
      .desc{font-size:12px;color:#475569;margin-bottom:4px}
      ul{padding-left:16px} li{margin-bottom:3px}
      @page{size:A4;margin:0}
      @media print{body{-webkit-print-color-adjust:exact;print-color-adjust:exact}.item{break-inside:avoid}}
    </style></head><body><div class="page">
      <aside class="side">
        <h1>${esc(b.name)}</h1>
        <div class="subtitle">${esc(b.title)}</div>
        <h3>联系方式</h3>
        ${metaParts.map((m) => `<p>${m}</p>`).join('')}
        <h3>专业技能</h3>
        ${(c.skillGroups || []).map((g) => `<p style="font-weight:700;margin-top:8px">${esc(g.category)}</p><div>${(g.items || []).map((i) => `<span class="tag">${esc(i)}</span>`).join('')}</div>`).join('')}
        ${certHtml ? `<h3>荣誉证书</h3><div>${certHtml}</div>` : ''}
      </aside>
      <main class="main">
        ${c.summary ? `<h2>个人简介</h2><p class="desc">${esc(c.summary)}</p>` : ''}
        ${workHtml ? `<h2>工作经历</h2>${workHtml}` : ''}
        ${projHtml ? `<h2>项目经历</h2>${projHtml}` : ''}
        ${eduHtml ? `<h2>教育背景</h2>${eduHtml}` : ''}
      </main>
    </div></body></html>`;
  }

  const isTech = templateCode === 'tech-dev';
  const isClassic = templateCode === 'classic-clean';
  return `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><style>
    *{box-sizing:border-box;margin:0;padding:0}
    body{font-family:-apple-system,'PingFang SC','Microsoft YaHei',sans-serif;color:#1e293b;background:#fff;font-size:12.5px;line-height:1.65;padding:${isTech ? '0' : '34px 40px'}}
    .header{${isTech ? `background:#0f172a;color:#fff;padding:28px 40px;border-bottom:4px solid ${color}` : isClassic ? 'text-align:center;border-bottom:2px solid #0f172a;padding-bottom:14px;margin-bottom:16px' : `border-bottom:2px solid ${color};padding-bottom:14px;margin-bottom:16px`}}
    .header h1{font-size:25px;font-weight:800;color:${isTech ? '#fff' : '#0f172a'}}
    .header .title{font-size:13.5px;color:${isTech ? '#7dd3fc' : color};font-weight:600;margin-top:3px}
    .header .meta{font-size:11.5px;color:${isTech ? '#cbd5e1' : '#64748b'};margin-top:6px}
    .body{${isTech ? 'padding:24px 40px 34px' : ''}}
    .summary{background:#f0f7ff;border-left:3px solid ${color};padding:10px 14px;border-radius:6px;margin-bottom:16px;color:#334155}
    h2{font-size:14px;font-weight:700;color:${isClassic ? '#0f172a' : color};margin:16px 0 9px;padding-bottom:4px;border-bottom:${isClassic ? '1px solid #cbd5e1' : '1.5px solid #dbeafe'}}
    .skill-row{margin-bottom:6px;display:flex;gap:8px;align-items:baseline}
    .skill-cat{font-weight:700;color:#0f172a;min-width:78px;font-size:12px}
    .tag{display:inline-block;background:#eff6ff;color:#1d4ed8;border:1px solid #bfdbfe;padding:1px 8px;border-radius:999px;font-size:11px;margin:2px 4px 2px 0}
    .item{margin-bottom:12px;${isClassic ? '' : 'padding-left:10px;border-left:2px solid #dbeafe'}}
    .item-head{display:flex;align-items:baseline;gap:8px;flex-wrap:wrap;margin-bottom:3px}
    .role{color:${color};font-weight:600;font-size:12px}
    .period{margin-left:auto;color:#64748b;font-size:11.5px}
    .tech{font-size:11.5px;color:#0369a1;margin-bottom:3px;font-weight:500}
    .desc{font-size:12px;color:#475569;margin-bottom:4px}
    ul{padding-left:18px} li{margin-bottom:3px}
    @page{size:A4;margin:10mm 12mm}
    @media print{body{padding:0!important;-webkit-print-color-adjust:exact;print-color-adjust:exact}.item,.summary{break-inside:avoid}h2{break-after:avoid}}
  </style></head><body>
    <header class="header">
      <h1>${esc(b.name)}</h1>
      <div class="title">${esc(b.title)}</div>
      <div class="meta">${metaParts.join(' · ')}</div>
    </header>
    <div class="body">
      ${c.summary ? `<div class="summary">${esc(c.summary)}</div>` : ''}
      ${skillHtml ? `<h2>专业技能</h2>${skillHtml}` : ''}
      ${workHtml ? `<h2>工作经历</h2>${workHtml}` : ''}
      ${projHtml ? `<h2>项目经历</h2>${projHtml}` : ''}
      ${eduHtml ? `<h2>教育背景</h2>${eduHtml}` : ''}
      ${certHtml ? `<h2>证书与荣誉</h2><div>${certHtml}</div>` : ''}
    </div>
  </body></html>`;
}
