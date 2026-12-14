"""运行 Vite 后执行 python3 tests/practice.py [URL]，使用独立的 Chrome 上下文。"""
import sys
from playwright.sync_api import sync_playwright, expect

with sync_playwright() as pw:
    browser = pw.chromium.launch(channel="chrome")
    page = browser.new_page(viewport={"width": 1024, "height": 680})
    page.set_default_timeout(3500)
    page.goto(sys.argv[1] if len(sys.argv) > 1 else "http://localhost:1420")
    def click(label):
        page.get_by_role("button", name=label, exact=True).click()
    expect(page.get_by_role("heading", name="今日备战")).to_be_visible()
    click("设置目标")
    page.get_by_placeholder("例如，后端开发工程师").fill("测试开发")
    click("保存目标")
    page.reload()
    expect(page.get_by_text("测试开发", exact=True)).to_be_visible()
    click("开始背题")
    click("新增题卡")
    page.get_by_placeholder("面试官会怎么问？").fill("如何验证改动？")
    page.get_by_placeholder("写下回答要点").fill("对比相同负载下的延迟")
    click("保存题卡")
    expect(page.get_by_text("对比相同负载下的延迟")).to_have_count(0)
    click("查看要点")
    expect(page.get_by_text("对比相同负载下的延迟")).to_be_visible()
    click("没记住")
    page.reload()
    click("背题训练")
    expect(page.locator("h2")).to_have_text("如何验证改动？")
    click("查看要点")
    click("记住了")
    page.reload()
    click("背题训练")
    expect(page.locator("h2")).not_to_have_text("如何验证改动？")

    # 用独立数据模拟桌面命令，不读用户简历或调用真实模型。
    page.add_init_script("""
    let resumes = [], finished = false;
    const messages = [{id:1,role:'ASSISTANT',content:'怎样衡量性能？'}];
    window.__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (cmd,args) => {
        if(cmd === 'create_resume'){
          resumes = [{id:1,title:'测试',targetRole:'开发',versions:[{contentJson:'{}'}]}];
          return 1;
        }
        if(cmd === 'send_interview_message'){
          messages.push({id:2,role:'USER',content:args.userContent});
          return {reply:'如何处理长尾请求？',roundCount:1};
        }
        if(cmd === 'finish_interview') finished = true;
        if(cmd === 'start_interview'){ window.requestText = args.resumeText; return 1; }
        return ({
          list_ai_providers:[{active:true,name:'测试模型'}],
          list_interviewers:[{id:1,name:'张老师',difficulty:'中级',dimensions:[]}],
          list_knowledge_folders:{totalDocs:0,folders:[]},list_resumes:resumes,
          list_interview_history:[{sessionId:1,interviewerName:'张老师',status:'FINISHED',overallScore:null}],
          get_interview_report:finished ? {overallScore:70,reportMarkdown:'建议补充错误率'} : null,
          get_interview_session:{sessionId:1,candidateName:'候选人',interviewer:{name:'张老师'},status:finished?'FINISHED':'IN_PROGRESS',messages},
        })[cmd] ?? null;
      }
    };
    """)
    page.reload()
    click("简历中心")
    click("新建简历")
    click("使用默认模板创建")
    heading = page.get_by_text("AI 简历助手", exact=True).first
    expect(heading).to_be_visible()
    assert heading.bounding_box()["height"] < 24
    click("添加项目")
    click("引导写亮点")
    page.get_by_placeholder("遇到了什么问题？").fill("报表慢")
    page.get_by_placeholder("你具体做了什么？").fill("优化查询")
    page.get_by_placeholder("效果如何验证？").fill("耗时减半")
    click("写入项目亮点")
    expect(page.get_by_placeholder("STAR 工程亮点")).to_have_value("针对报表慢，优化查询，耗时减半。")
    click("发起模拟面试")
    click("背题训练")
    q = page.locator("h2").inner_text()
    click("用这题模拟面试")
    click("开始模拟面试")
    expect(page.get_by_placeholder("输入岗位要求或想练的题目")).to_have_value(q)
    click("进入面试间")
    page.wait_for_function("window.requestText")
    sent = page.evaluate("window.requestText")
    assert q in sent and "耗时减半" in sent
    page.get_by_placeholder("输入你的回答").fill("看响应时间")
    click("发送")
    expect(page.get_by_text("如何处理长尾请求？")).to_be_visible()
    click("结束并生成报告")
    page.locator(".el-message-box").get_by_text("结束并生成报告", exact=True).click()
    expect(page.get_by_text("建议补充错误率")).to_be_visible()
    expect(page.get_by_text("面试间 #1")).to_have_count(0)
    page.get_by_text("完整问答原对话").click()
    click("加入背题")
    expect(page.get_by_placeholder("面试官会怎么问？")).to_have_value("怎样衡量性能？")
    expect(page.get_by_placeholder("写下回答要点")).to_have_value("看响应时间")
    page.get_by_placeholder("写下回答要点").fill("关注高分位延迟和错误率")
    click("保存题卡")
    page.reload()
    click("背题训练")
    expect(page.locator("h2")).to_have_text("怎样衡量性能？")
    click("查看要点")
    expect(page.get_by_text("关注高分位延迟和错误率")).to_be_visible()
    click("记住了")
    page.add_init_script("const start = Date.now(); Date.now = () => start + 86401000;")
    page.reload()
    click("背题训练")
    expect(page.locator("h2")).to_have_text("如何验证改动？")
    click("查看要点")
    click("记住了")
    expect(page.locator("h2")).to_have_text("怎样衡量性能？")

    click("面试题库")
    page.get_by_placeholder("搜索题目、分类或答案").fill("联合索引")
    click("练这题")
    expect(page.locator("h2")).to_contain_text("联合索引")
    page.get_by_placeholder("先开口回答").fill("从最左列开始")
    click("专注模式")
    click("退出专注")
    click("成长分析")
    click("背题训练")
    expect(page.get_by_placeholder("先开口回答")).to_have_value("从最左列开始")
    click("查看要点")
    click("没记住")
    click("成长分析")
    expect(page.get_by_text("什么情况下联合索引能减少查询开销？")).to_be_visible()
    click("重新练习")
    expect(page.locator("h2")).to_contain_text("联合索引")

    click("求职管理")
    click("添加岗位")
    jd = "熟悉自动化测试" * 90
    page.get_by_placeholder("公司名称").fill("测试公司")
    expect(page.get_by_placeholder("应聘岗位")).to_have_value("测试开发")
    page.get_by_placeholder("粘贴岗位要求").fill(jd)
    click("保存岗位")
    page.reload()
    click("求职管理")
    click("针对岗位模拟")
    expect(page.get_by_placeholder("输入岗位要求或想练的题目")).to_have_value("测试开发\n" + jd)
    click("项目深挖")
    expect(page.get_by_placeholder("输入岗位要求或想练的题目")).to_have_value("测试开发\n" + jd)
