import { computed, ref } from 'vue';

const starter = [
  ['自我介绍', '请用一分钟介绍自己，为什么适合这个岗位？', '先说与岗位最相关的经验，再用一个项目证明能力。说清你的职责、具体行动和可核实的结果，最后点出与岗位要求的联系。'],
  ['项目深挖', '你在最近的项目里解决过什么难题？', '交代业务影响和限制，区分团队目标与个人贡献。比较两种可选方案，说明取舍、实施过程、验证结果及仍然存在的风险。'],
  ['行为面试', '遇到团队意见不一致，你怎么推动决策？', '举一次具体分歧，分别说出双方关心的风险、共同目标、验证方式和最终结果。补充你根据哪些证据改变过判断。'],
  ['项目深挖', '上线后指标变差，你会如何处理？', '先确认指标口径和影响范围，必要时回滚止损。对比版本、流量和依赖变化，通过日志和链路定位瓶颈，再验证修复并补回归测试。'],
  ['数据库', '什么情况下联合索引能减少查询开销？', '以索引 (a,b) 为例，按 a 等值、b 范围查询时可定位连续区间。单查 b 通常不能直接按前缀定位。结合执行计划、扫描行数和回表成本验证。'],
  ['并发', '如何避免同一笔订单被重复处理？', '给同一业务请求分配稳定的幂等键，用唯一约束和事务保证状态只更新一次。重复请求返回已有结果，外部调用也要支持幂等或对账补偿。'],
  ['缓存', '热点缓存过期时，如何避免数据库被压垮？', '让并发请求共享一次回源，获得锁后再次检查缓存。允许短暂旧数据时可异步刷新。设置等待上限、限流和降级，观察回源量与尾延迟。'],
  ['网络', '一次请求超时后，什么时候可以重试？', '超时不能证明服务端没有执行。先判断操作是否幂等、故障是否短暂，再设置总超时、次数上限和带随机抖动的退避，避免重试放大流量。'],
  ['前端', '页面交互卡顿时，你如何定位原因？', '在相同设备和数据量下复现，录制性能轨迹，区分脚本长任务、布局和绘制。针对瓶颈拆分任务、减少重复布局或虚拟化长列表，再比较交互延迟。'],
  ['反问', '面试结束时，你想了解什么？', '结合面试里提到的业务挑战，询问入职前三个月的成功标准、当前最大难点，以及这个岗位能独立负责的范围。'],
];
export type Card = { topic: string; question: string; answer: string; due: number; streak: number; reviewed?: number };
export const key = 'mianshi.practice.v1';
export const cards = ref<Card[]>(JSON.parse(localStorage.getItem(key) || 'null') ??
  starter.map(([topic, question, answer]) => ({ topic, question, answer, due: 0, streak: 0 })));
export const now = ref(Date.now());
export const pending = computed(() => cards.value.filter(c => c.due <= now.value)
  .sort((a,b) => Number(!a.due) - Number(!b.due) || a.due - b.due));
export const selected = ref<Card>();
export const current = computed(() => selected.value ?? pending.value[0]);

export const clock = computed(() => new Date(now.value));
export const reviewed = computed(() => cards.value.filter(c => c.reviewed && new Date(c.reviewed).toDateString() === clock.value.toDateString()));
export const target = ref<{ role: string; date: string; count: number }>(
  JSON.parse(localStorage.getItem('mianshi.goal') || 'null') ?? { role: '', date: '', count: 5 }
);
