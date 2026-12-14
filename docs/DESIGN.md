# AI 面试官与简历优化助手 — 系统设计文档

> **项目目录**：`/Users/ls/code/mianshi`  
> **设计日期**：2026-12-13  
> **定位**：单机开箱即用、零外部 Agent 框架、无向量模型/无向量库、前后端不分离的现代 Java 全栈 AI 面试官与简历优化平台。

---

## 1. 核心约束与技术栈选型

### 1.1 硬性约束
- **开发语言**：Java 21（LTS）
- **无 Agent 框架**：不引入 Spring AI、LangChain4j、AgentScope 等框架，完全手写 LLM 客户端、状态机、决策循环、工具调用与记忆管理
- **前后端不分离**：服务端渲染（SSR），零独立前端构建链，单 JAR 启动即用
- **仅使用纯文本大模型**：对接任意 OpenAI-Compatible 文本接口（DeepSeek、通义千问、智谱、OpenAI、Ollama 等）
- **无向量模型、无向量库**：基于 SQLite 原生 FTS5（BM25）+ 目录树索引 + 文本模型查询扩展实现无向量 RAG
- **数据库**：SQLite 单文件嵌入式数据库，使用 **MyBatis-Plus**（不使用 Spring JDBC）与 **Lombok**

### 1.2 现代技术栈清单

| 模块 | 选型 | 说明 |
| --- | --- | --- |
| 运行时 | Java 21 (LTS) | 开启虚拟线程（`spring.threads.virtual.enabled=true`），用 `record` 定义 DTO、Text Blocks（`"""`）编写 Prompt |
| Web 底座 | Spring Boot 3.4.x | Spring MVC + `SseEmitter` 流式推送，无需引入复杂 WebFlux |
| 持久化 | MyBatis-Plus 3.5.9+ (`mybatis-plus-spring-boot3-starter`) | `BaseMapper`、`LambdaQueryWrapper`、`PaginationInnerInterceptor(DbType.SQLITE)`、`JacksonTypeHandler`、自动填充 |
| 数据库 | SQLite (`org.xerial:sqlite-jdbc`) + HikariCP | 开启 `WAL` 模式、`busy_timeout=5000`、`foreign_keys=ON` |
| 样板简化 | Lombok | `@RequiredArgsConstructor`、`@Data`、`@Builder`、`@Slf4j` |
| 大模型接入 | JDK 21 `java.net.http.HttpClient` + Jackson | 纯手写同步 JSON 与 `BodyHandlers.ofLines()` SSE 流式解析 |
| 视图层（SSR） | Thymeleaf 3.1 + Tailwind CSS + Alpine.js 3 | 零构建工具；原生 `fetch` ReadableStream 渲染 SSE 流；`marked.js + highlight.js` 渲染 Markdown 与代码高亮 |
| 文档解析与解压 | Apache PDFBox 3.x + JDK `ZipInputStream` + `commons-compress` (`xz`) | 解析 `.md/.txt/.pdf/.docx`；安全解压 `.zip/.tar.gz/.7z`（兼容 UTF-8/GBK） |
| 语音合成 | Microsoft Edge-TTS（JDK 21 原生 `WebSocket` + CLI 兜底） | 免费高自然度神经网络语音，本地 MP3 缓存 |
| 简历多格式导出 | OpenHTMLtoPDF + Apache POI XWPF + 模板渲染 | 支持导出 PDF、Word (`.docx`)、Markdown (`.md`)、单文件 HTML (`.html`) |

---

## 2. 完整功能清单

### 2.1 登录与基础安全
- 账号密码登录、登出与默认管理员初始化（`PBKDF2WithHmacSHA256` 加盐哈希）
- 图形验证码：JDK `BufferedImage` + `Graphics2D` 生成 4 位干扰线验证码，存 `HttpSession`，一次性校验防重放
- Spring MVC `HandlerInterceptor` 统一鉴权拦截与个人密码修改

### 2.2 树形资料库与大文件上传（无向量 RAG）
- **大文件分片上传与断点续传**：按 2MB 切片，支持秒传、断网/刷新续传、服务端重启保留上传进度
- **压缩包安全解压并保留原层级**：支持 `.zip / .tar.gz / .7z`，防 Zip Slip 路径穿越与 Zip Bomb，过滤系统隐藏文件，按压缩包内原始多级目录结构自动建树并入库
- **树形文件管理**：左侧多级目录树 + 右侧文件区，支持新建/重命名/删除目录（级联清理子目录、切片、FTS5 索引与本地文件）、目录树与切片预览、检索调试台
- **无向量检索增强**：按章节标题切片 + 中文分词预处理 + SQLite FTS5 BM25 + 目录路径加权 + 文本模型查询词扩展 + 邻近块补全

### 2.3 多面试官管理
- 自由新建、编辑、复制、删除多个不同人设与岗位的 AI 面试官
- 独立配置：名称、岗位方向、难度、头像标识、专属系统提示词（`system_prompt`）、考察维度与最大轮次
- 独立配置 Edge-TTS 音色与语速（支持在线试听）
- 独立绑定资料：支持按**整个文件夹**（自动包含其下所有子目录与新增文件）或**单个文件**绑定

### 2.4 AI 面试间（自研 Agent + 语音播报）
- 选择面试官 + 关联简历（支持直接选用简历助手中的某份简历版本或粘贴文本）一键开面
- 六阶段可控面试状态机：开场破冰 → 项目深挖 → 基础原理 → 场景设计 → 候选人反问 → 生成报告
- 自研 Agent 动态决策（继续追问 / 给提示 / 切换下一题 / 进入下一阶段 / 结束面试），严格受绑定资料约束防幻觉
- SSE 流式打字机输出 + Edge-TTS 按句切分实时语音播报（静音开关、语速调节、单条重播）
- 支持 Markdown 与代码块输入、中断后续聊、提前结束并生成报告

### 2.5 暗中评分、复盘报告与历史记录
- 面试中每轮由 Agent 暗中打分、记录亮点与盲区（面试中隐藏分数）
- 结束后生成结构化复盘报告：综合得分、录用建议、各维度得分分布、逐题点评与改进建议
- 判分依据溯源：展示每道题命中的资料原文与目录章节路径
- 支持完整对话回放、一键导出 Markdown 复盘文档、历史面试分页筛选

### 2.6 简历优化助手与版本管理
- **从零生成**：输入目标岗位/JD 与零散经历，按 STAR 法则扩写量化生成结构化简历
- **已有简历优化**：上传 `.pdf/.docx/.md/.txt` 或粘贴文本，输出岗位匹配诊断报告 + 逐条改写 Diff 对比（支持单条或全部采纳）
- **4 套精美 A4 模板与实时预览**：极简现代、商务双栏、极客技术、经典单栏，支持主题色与行距微调
- **多格式导出**：PDF（OpenHTMLtoPDF + `@media print` 兜底）、Word（`.docx`）、Markdown（`.md`）、独立 HTML（`.html`）
- **版本管理**：不可变快照机制、手动/AI 自动留档、自定义版本标签、版本时间线、任意双版本 Diff 对比、无损一键回滚、指定版本导出与模拟面试关联

---

## 3. 核心模块详细设计

### 3.1 自研 Agent 内核（无框架）

#### 六阶段状态机（`InterviewStage`）
1. `OPENING`（开场破冰与自我介绍）
2. `PROJECT_DEEP_DIVE`（结合简历核心项目逐层深挖）
3. `TECH_FOUNDATION`（按岗位考察维度深挖底层原理）
4. `SCENARIO_DESIGN`（开放性业务架构与故障排查场景）
5. `CANDIDATE_QA`（候选人反问 1–2 轮与收尾）
6. `REPORTING` → `FINISHED`（汇总暗中评分生成最终报告）

#### 双步分离决策循环（杜绝 JSON 泄露到前端）
1. **感知组装（Context Assembly）**：拼装面试官人设、当前阶段目标、简历内容、历史阶段摘要、最近 6–8 轮窗口对话、已考察维度清单。
2. **决策与检索（Planner，非流式 JSON）**：调用文本模型输出结构化决策 JSON：
   ```json
   {
     "action": "FOLLOW_UP | HINT | NEXT_QUESTION | ADVANCE_STAGE | FINISH",
     "search_keywords": ["缓存雪崩", "过期时间随机值", "熔断降级"],
     "evaluation": {
       "dimension": "Redis 缓存架构",
       "score": 4,
       "strengths": "准确说明了缓存击穿与穿透的区别",
       "weaknesses": "未提及分布式锁续期与兜底降级方案"
     },
     "next_instruction": "围绕分布式锁超时续期继续追问一层，语气专业自然"
   }
   ```
3. **规则兜底与工具执行（Guardrail + ToolRegistry）**：
   - 同一题追问超过上限（默认 2 次）强制转 `NEXT_QUESTION`；
   - 当前阶段达到最大轮次强制转 `ADVANCE_STAGE`；
   - 若 `search_keywords` 非空，自动调用自研 `KnowledgeSearchTool` 从该面试官绑定的树形资料中召回片段。
4. **面试官发言（Speaker，SSE 流式）**：将决策指令与 `<reference id="1" source="目录/文件名 > 章节">...</reference>` 注入发言 Prompt，附加防幻觉约束（严格以资料为准，未覆盖明确说明），通过 `SseEmitter` 逐字推送，流结束后落库并记录引用 `chunk_id`。

#### 分层记忆管理
- **静态档案层**：面试官 System Prompt + 候选人简历摘要（常驻顶部）。
- **短期窗口层**：当前阶段最近 6–8 轮完整问答。
- **阶段摘要层**：每次 `ADVANCE_STAGE` 时，用文本模型将上一阶段压缩为 ≤200 字结构化纪要写入 `interview_session.stage_summary`。

---

### 3.2 大文件分片续传、安全解压与无向量树形 RAG

#### 分片上传协议
1. `GET /api/upload/check?fileHash=&fileName=&totalChunks=&folderId=`：检查是否秒传或返回已上传分片索引数组 `uploadedChunks`。
2. `POST /api/upload/chunk`：接收分片写入 `data/uploads/tmp/{fileHash}/{chunkIndex}.part`，更新 `upload_task`。
3. `POST /api/upload/merge`：NIO `FileChannel.transferFrom()` 顺序合并，清理临时目录，提交虚拟线程异步执行 `EXTRACTING → INDEXING → READY`。

#### 压缩包保留原层级解压
- 严格校验 `targetPath.normalize().startsWith(extractRoot)` 防 Zip Slip；限制单包最大文件数（200）与总大小（500MB）防 Zip Bomb。
- 自动过滤 `__MACOSX`、`.DS_Store` 及非文本文档；递归在 `knowledge_folder` 中按原始相对路径建树，并将 `.md/.txt/.pdf/.docx` 挂在对应 `folder_id` 下。

#### 三段式无向量混合检索
1. **预处理索引**：按标题/自然段切片（500–800 字，80 字重叠），`heading_path` 拼接完整目录层级（如 `Java面经 / 并发编程 / AQS.md > 独占锁`）；Java 侧中英混合分词（中文 Bigram + 停用词过滤 + 英文词元保留小写）后写入 `knowledge_chunk_fts`（SQLite FTS5）。
2. **查询扩展 + BM25 召回**：利用决策步提取的同义词与核心术语，在限定 `doc_id` 范围内执行 `bm25(knowledge_chunk_fts)` 排序召回 Top 8，并对命中 `heading_path` 的切片加权。
3. **邻近块补全**：对 Top 3–5 命中块顺带拉取相邻 `chunk_index ± 1`（受字符预算控制），避免关键结论被截断。

---

### 3.3 Edge-TTS 面试官语音
- **主模式（纯 Java 21）**：`java.net.http.WebSocket` 直连 Edge-TTS 端点发送 SSML，接收 MP3 二进制帧并按 `SHA-256(voice + rate + text)` 缓存至 `data/tts_cache/`。
- **兜底模式**：配置项 `app.tts.mode: websocket | cli`，支持无缝切到本机 `edge-tts` 命令。
- **低延迟播报**：前端接收 SSE 文本流时按标点（`。！？；\n`）切分短句队列，异步请求 `GET /api/tts/speak` 并顺序播放。

---

### 3.4 简历优化助手与版本管理
- **结构化 JSON 模型（`ResumeContent`）**：包含 `basicInfo`、`summary`、`skillGroups`、`workExperiences`、`projectExperiences`、`educations`、`certifications`。
- **4 套 A4 模板**：`modern-minimal`、`executive-two-col`、`tech-dev`、`classic-clean`，共用一套结构化数据，支持主题色与紧凑/标准行距切换。
- **版本快照机制**：
  - `resume_doc` 记录当前指针（`current_version_no`、`current_version_id`）；
  - `resume_version` 保存每次不可变完整快照（`version_no`、`version_tag`、`source_type`、`change_summary`、`template_code`、`theme_color`、`content_json`）；
  - 支持草稿覆盖保存、另存新版本、任意双版本按模块 Diff 对比、无损一键回滚（基于旧版生成最新版本号）、指定版本导出及面试会话绑定 `resume_version_id`。

---

## 4. SQLite 数据库表结构设计（12 张表 + 1 张 FTS5 虚拟表）

> 启动时执行：`PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;`  
> 所有时间字段统一使用 ISO-8601 文本格式（由 MyBatis-Plus `MetaObjectHandler` 自动填充），JSON 字段通过 `JacksonTypeHandler` 自动映射。

| 序号 | 表名 | 职责 | 核心字段 |
| --- | --- | --- | --- |
| 1 | `sys_user` | 用户账号 | `id`, `username`, `password_hash`, `salt`, `nickname`, `role`, `created_at`, `updated_at` |
| 2 | `interviewer` | 多面试官配置 | `id`, `name`, `role_title`, `difficulty`, `avatar_emoji`, `system_prompt`, `dimensions_json`, `max_rounds`, `tts_voice`, `tts_rate`, `created_at`, `updated_at` |
| 3 | `knowledge_folder` | 树形资料目录 | `id`, `parent_id`, `name`, `full_path`, `source_archive`, `created_at`, `updated_at` |
| 4 | `knowledge_doc` | 资料文档 | `id`, `folder_id`, `title`, `file_name`, `relative_path`, `file_type`, `file_size`, `file_hash`, `storage_path`, `toc_json`, `chunk_count`, `status`, `error_msg`, `created_at`, `updated_at` |
| 5 | `knowledge_chunk` | 文档切片 | `id`, `doc_id`, `chunk_index`, `heading_path`, `content`, `tokenized_content`, `char_count`, `created_at` |
| 6 | `knowledge_chunk_fts` | FTS5 全文索引虚拟表 | `chunk_id` (UNINDEXED), `doc_id` (UNINDEXED), `heading_path_tokens`, `tokenized_content` |
| 7 | `upload_task` | 分片上传断点续传 | `id`, `file_hash`, `file_name`, `file_size`, `chunk_size`, `total_chunks`, `uploaded_chunks_json`, `target_folder_id`, `status`, `error_msg`, `created_at`, `updated_at` |
| 8 | `interviewer_knowledge_rel` | 面试官与资料/目录绑定 | `id`, `interviewer_id`, `target_type` (`FOLDER`/`DOC`), `target_id`, `created_at` |
| 9 | `interview_session` | 面试会话主表 | `id`, `user_id`, `interviewer_id`, `candidate_name`, `resume_id`, `resume_version_id`, `resume_text`, `current_stage`, `round_count`, `follow_up_count`, `stage_summary`, `status`, `created_at`, `finished_at` |
| 10 | `interview_message` | 面试对话流水 | `id`, `session_id`, `stage`, `role`, `content`, `agent_action`, `thought_json`, `cited_chunk_ids_json`, `tts_audio_path`, `prompt_tokens`, `completion_tokens`, `created_at` |
| 11 | `question_evaluation` / `interview_report` | 逐题暗中评估与最终复盘报告 | 评估：`id`, `session_id`, `stage`, `dimension`, `question_summary`, `score`, `strengths`, `weaknesses`, `cited_chunk_ids_json`；报告：`id`, `session_id`, `overall_score`, `recommendation`, `dimension_scores_json`, `report_markdown` |
| 12 | `resume_doc` / `resume_version` / `resume_optimization_log` | 简历主表、版本快照与 AI 诊断日志 | `resume_doc` 存主信息与当前版本指针；`resume_version` 存不可变快照；`resume_optimization_log` 存诊断评分与改写 Diff |

---

## 5. 页面路由与核心接口规划

### 5.1 SSR 页面路由（Thymeleaf）
- `GET /login`：登录页（含图形验证码）
- `GET /`：面试大厅（多面试官卡片、选择简历/版本、一键开面）
- `GET /interview/{sessionId}`：AI 面试间（SSE 流式对话 + Edge-TTS 播报 + 阶段条 + 资料溯源抽屉）
- `GET /interviewers`：多面试官管理页（Prompt、音色试听、按目录/文件绑定资料）
- `GET /knowledge`：树形资料库管理页（分片断点续传、压缩包解压、目录树、切片预览、检索调试台）
- `GET /resume` & `GET /resume/{resumeId}`：简历优化助手（生成/优化、Diff 对比、4 套 A4 模板预览、多格式导出、版本时间线与双版本对比）
- `GET /history` & `GET /report/{sessionId}`：历史面试列表与复盘报告页

### 5.2 核心 API 接口
- **认证**：`GET /auth/captcha`、`POST /auth/login`、`POST /auth/logout`、`POST /api/user/password`
- **分片上传与资料库**：`GET /api/upload/check`、`POST /api/upload/chunk`、`POST /api/upload/merge`、`GET /api/upload/task/{id}`、`GET/POST/DELETE /api/knowledge/folders`、`GET/DELETE /api/knowledge/docs`、`POST /api/knowledge/search`
- **面试官与面试**：`GET/POST/PUT/DELETE /api/interviewers`、`POST /api/interview/start`、`POST /api/interview/{id}/chat`（SSE）、`POST /api/interview/{id}/finish`、`GET /api/tts/speak`
- **简历与版本**：`GET/POST/PUT/DELETE /api/resumes`、`POST /api/resumes/generate`、`POST /api/resumes/{id}/optimize`、`GET /api/resumes/{id}/versions`、`POST /api/resumes/{id}/versions/{verId}/rollback`、`GET /api/resumes/{id}/diff?v1=&v2=`、`GET /api/resumes/{id}/export?format=pdf|docx|md|html&versionId=`

---

## 6. Java 项目包结构

```text
src/main/java/com/mianshi/
├── MianshiApplication.java
├── config/                  # MyBatis-Plus 配置、SQLite WAL 初始化、拦截器、LlmProperties、TtsProperties
├── auth/                    # 图形验证码生成器、PBKDF2 密码工具、登录拦截器
├── llm/                     # 纯手写 JDK21 HttpClient OpenAI 兼容客户端（同步 JSON + 流式 SSE）
├── tts/                     # Edge-TTS 客户端（JDK21 WebSocket 主实现 + CLI 兜底 + 本地音频缓存）
├── rag/                     # 文档解析(MD/TXT/PDF/DOCX)、安全解压、树形入库、中文分词、FTS5 混合检索
├── agent/                   # 自研状态机、双步决策器、记忆管理器、PromptBuilder、自研 ToolRegistry
├── resume/                  # 简历生成/JD诊断/Diff对比、版本快照与回滚、PDF/DOCX/MD/HTML 多格式导出
├── entity/                  # MyBatis-Plus 实体类
├── mapper/                  # 继承 BaseMapper<T> 的 Mapper（含 FTS5 原生检索方法）
├── service/                 # 领域服务与异步任务编排
└── web/                     # Thymeleaf PageController + REST / SSE ApiController
```

---

## 7. 分阶段实施路线图

1. **阶段一：工程底座与登录鉴权**  
   初始化 Maven + Spring Boot 3.4 + Java 21 + MyBatis-Plus + Lombok + SQLite（WAL + 全量 `schema.sql`），完成纯手写 `OpenAiCompatibleClient`、图形验证码登录与统一布局模板。
2. **阶段二：树形资料库、分片续传与无向量 RAG**  
   完成分片上传断点续传、`.zip/.tar.gz/.7z` 保留层级安全解压、多格式文本解析切片、中文分词 + FTS5 BM25 检索与 `/knowledge` 树形管理页。
3. **阶段三：多面试官管理与 Edge-TTS 语音**  
   完成 `/interviewers` 多面试官配置（System Prompt、音色试听、按目录/文件绑定资料）及 JDK 21 原生 Edge-TTS WebSocket 合成与缓存。
4. **阶段四：自研 Agent 面试间与复盘闭环**  
   完成六阶段状态机、双步决策循环、防幻觉资料引用注入、SSE + 逐句语音播报面试间、暗中评分、复盘报告页与历史记录。
5. **阶段五：简历优化助手、精美模板与版本管理**  
   完成从零生成与已有简历诊断/Diff 优化、4 套 A4 模板实时预览、PDF/DOCX/MD/HTML 多格式导出、版本快照/双版本对比/无损回滚，并与面试大厅打通联动。
