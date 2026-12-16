import test from 'node:test';
import assert from 'node:assert/strict';
import {presentPlanQuestions, parsePlanQuestionsBlock, stripPlanProtocolBlocks} from '../src/utils/planModeStore.ts';
import {loadChatSessions, saveChatSessions} from '../src/utils/resumeChatHistory.ts';

const payload = JSON.stringify({title:'需求澄清',questions:[{id:'q1',title:'重试上限策略',options:['固定3次','项目配置']}]});
const fence = (lang, raw) => '```'+lang+'\n'+raw+'\n```';
const question = fence('plan_questions',payload);
const plain = fence('json',payload);

test('valid repeated plan questions give one card with JSON, Java and Diff untouched', () => {
  const java = fence('java','String result = "keep";');
  const diff = fence('diff','+ new');
  const reply = ['说明',question,plain,java,question,diff,'结尾'].join('\n\n');
  for (const streaming of [true,false]) {
    const shown=presentPlanQuestions(reply,streaming);
    assert.deepEqual(shown.questions.questions[0].options.map(o=>o.label),['固定3次','项目配置']);
    assert.doesNotMatch(shown.markdown,/plan_questions/);
    for (const preserved of [plain,java,diff,'结尾']) assert.ok(shown.markdown.includes(preserved));
  }
});
test('incomplete reserved fence queues while streaming; malformed output is readable once', () => {
  const malformed='```plan_questions\n{"questions":';
  assert.deepEqual(presentPlanQuestions('引导\n\n'+malformed,true),{markdown:'引导',questions:null,pending:true});
  assert.deepEqual(presentPlanQuestions(malformed),{markdown:malformed,questions:null,pending:false});
  const closed=malformed+'\n```';
  assert.deepEqual(presentPlanQuestions(closed,true),{markdown:closed,questions:null,pending:false});
});
test('plain, quoted, nested and inline source lookalikes are not UI protocols', () => {
  const quoted=question.split('\n').map(l=>'> '+l).join('\n');
  const nested='- 示例\n'+question.split('\n').map(l=>'  '+l).join('\n');
  const literal='字面量 `<plan_progress id="a">`';
  for (const ordinary of [payload,plain,quoted,nested,literal,'````txt\n'+question+'\n````']) {
    assert.equal(parsePlanQuestionsBlock(ordinary),null);
    assert.equal(stripPlanProtocolBlocks(ordinary),ordinary);
  }
});
test('only assistant messages persist provider length metadata in their own session', () => {
  const data=new Map();
  const store={getItem:k=>data.get(k)??null,setItem:(k,v)=>data.set(k,v)};
  const greeting={role:'assistant',content:''};
  const a=loadChatSessions('a',greeting,store);
  a.sessions[0].messages=[
    {role:'user',content:'继续',finishReason:'length'},
    {role:'assistant',content:'部分回答',finishReason:'length'},
  ];
  saveChatSessions('a',a,store);
  assert.deepEqual(loadChatSessions('a',greeting,store).sessions[0].messages,[
    {role:'user',content:'继续'},{role:'assistant',content:'部分回答',finishReason:'length'},
  ]);
  assert.equal(loadChatSessions('b',greeting,store).sessions[0].messages[0].finishReason,undefined);
});
