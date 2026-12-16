# ADR 0004：工作台提示词的上下文边界

## 决策

保留 Rust 的单一工作台提示词构建入口；普通会话和协作阶段共用它。固定规则、当前项目材料、本轮上下文分别组合。已启用的仓库规则只约束适用目录，普通文档、历史、工具结果和协作说明不能授权操作。工作模式才载入计划与工作流状态，学习模式才载入学习进度。

工作模式明确时先限量查证，做必要的小改动，按实际检查报告结果；只问方案时不修改。学习模式区分查答案与练习，先给短例子或一个能作答的问题。聊天默认直接用自然语言答复。继续沿用已有可视化预算、会话模式锁和审批；提示词不替代程序限制。

## 参考的实际运行源码

- [Codex 0.178.0：基础编码指令](https://github.com/openai/codex/blob/1009efd55b938f3e7c7e04d2ca19e4e54b2d389d/codex-rs/protocol/src/prompts/base_instructions/default.md)。借鉴目录作用域和从相关检查开始的工作法。
- [Hermes Agent 1.0.4：系统提示词组装](https://github.com/NousResearch/hermes-agent/blob/3158e0779add50282a6fa69e16e4eb2a26a9a623/agent/system_prompt.py#L725-L808)。借鉴把稳定的代理指导与按任务提供的上下文分开。
- [Aider 0.86.0：Ask 模式提示词](https://github.com/Aider-AI/aider/blob/a4be6ccd87ebaa59b361f3f028d116ce1761b626/aider/coders/ask_prompts.py#L5-L16)。借鉴区分回答问题和修改代码，不把咨询自动变成实施。

以上是设计借鉴，不复制上游提示词。学习方式和图表限额是本项目的选择；测试覆盖提示拼装及现有程序边界，不代表任意模型都会始终遵循。
