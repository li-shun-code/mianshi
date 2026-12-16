import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const ROOT = process.cwd();
const DIST_DIR = path.join(ROOT, 'dist');

function findPlaywrightPython() {
  const candidates = [
    '/opt/homebrew/opt/python@3.12/bin/python3.12',
    '/opt/homebrew/bin/python3',
    'python3',
  ];
  for (const bin of candidates) {
    try {
      execFileSync(bin, ['-c', 'import playwright.sync_api'], { stdio: 'ignore' });
      return bin;
    } catch {
      // try next
    }
  }
  return null;
}

const PY_AUDIT_SCRIPT = String.raw`
import json
import mimetypes
import os
import sys
from urllib.parse import urlparse
from playwright.sync_api import sync_playwright, expect

dist_dir = os.path.abspath(sys.argv[1])
origin = "http://devnote.local"

mimetypes.add_type("application/javascript", ".js")
mimetypes.add_type("application/javascript", ".mjs")
mimetypes.add_type("text/css", ".css")
mimetypes.add_type("image/svg+xml", ".svg")
mimetypes.add_type("font/woff2", ".woff2")

def attach_dist_route(context):
    def handle_route(route):
        url = route.request.url
        parsed = urlparse(url)
        if parsed.netloc != "devnote.local":
            route.abort()
            return
        req_path = parsed.path or "/"
        if req_path.startswith("/api/"):
            route.fulfill(status=401, content_type="application/json", body='{"ok":false,"error":"unauthorized"}')
            return
        rel = req_path.lstrip("/") or "index.html"
        target = os.path.normpath(os.path.join(dist_dir, rel))
        if not target.startswith(dist_dir) or not os.path.isfile(target):
            target = os.path.join(dist_dir, "index.html")
        ctype, _ = mimetypes.guess_type(target)
        with open(target, "rb") as f:
            body = f.read()
        route.fulfill(status=200, content_type=ctype or "application/octet-stream", body=body)

    context.route("**/*", handle_route)

def run_viewport_check(browser, width, height):
    context = browser.new_context(viewport={"width": width, "height": height})
    attach_dist_route(context)
    page = context.new_page()
    page_errors = []
    console_errors = []
    page.on("pageerror", lambda err: page_errors.append(str(err)))
    page.on(
        "console",
        lambda msg: console_errors.append(msg.text)
        if msg.type in ("error", "warning")
        and (
            "ReferenceError" in msg.text
            or "Unhandled error" in msg.text
            or "before initialization" in msg.text
        )
        else None,
    )
    page.goto(origin + "/", wait_until="domcontentloaded", timeout=30000)
    page.wait_for_selector("textarea", timeout=15000)
    page.wait_for_timeout(600)
    expect(page).to_have_title("ls-agent")
    if width >= 1024:
        expect(page.locator("#workspace-sidebar").get_by_role("button", name="返回当前对话")).to_have_text("ls-agent")
    composer = page.locator("textarea").first
    composer_visible = composer.is_visible() & composer.evaluate("(e) => { const b=e.getBoundingClientRect(); return b.top>=0 && b.bottom<=innerHeight && b.right<=innerWidth; }")
    empty_heading = page.get_by_role("heading", name="有什么我可以帮你的？")
    heading_on_screen = empty_heading.count() == 1 and empty_heading.evaluate("(e) => { const b=e.getBoundingClientRect(); return b.top>=48 && b.bottom<=innerHeight; }")
    kit_removed = not page.get_by_text("技术方案对比", exact=True).count()
    pet_hidden = not page.locator("[title*='点击摸头']:visible").count()
    menu = page.get_by_role("button", name="添加或设置")
    page.keyboard.press("Tab")
    keyboard_stays_onscreen = page.evaluate("() => { const b=document.activeElement.getBoundingClientRect(); return b.left>=0 && b.right<=innerWidth; }")
    menu.focus()
    page.keyboard.press("Enter")
    item = page.get_by_role("button", name="添加文件")
    item.wait_for(state="visible", timeout=3000)
    page.wait_for_function("document.activeElement?.textContent?.trim() === '添加文件'")
    page.keyboard.press("Escape")
    item.wait_for(state="hidden", timeout=3000)
    attach_in_menu = menu.evaluate("(button) => document.activeElement === button")
    no_main_tool_grid = not page.get_by_role("button", name="工作台工具").count() and not page.get_by_role("button", name="工具箱与扩展").count()
    # Use the production app in an isolated context. The fixture deliberately rejects
    # the model call: a failure after accepting the first message must not unlock it.
    header = page.locator(".workspace-header-bar")
    mode = header.get_by_test_id("workspace-mode")
    locked = header.get_by_test_id("workspace-mode-locked")
    expect(mode).to_contain_text("聊天")
    assert not page.locator(".codex-composer [data-testid^='workspace-mode']").count()
    mode.click()
    page.get_by_role("menuitem", name="学习", exact=True).click()
    expect(mode).to_contain_text("学习")
    before = mode.bounding_box()
    assert before["x"] - header.bounding_box()["x"] < 72
    composer.fill("/quiz")
    composer.press("Enter")
    expect(locked).to_contain_text("学习")
    expect(page.get_by_text("本轮未完成：", exact=False).first).to_be_visible()
    assert not mode.count() and locked.evaluate("e => e.tagName === 'SPAN' && e.tabIndex < 0")
    assert abs(locked.bounding_box()["x"] - before["x"]) < 2
    composer.fill("/work")
    composer.press("Enter")
    expect(composer).to_have_value("")
    expect(locked).to_contain_text("学习")
    page.reload()
    expect(locked).to_contain_text("学习")
    composer.fill("/new")
    composer.press("Enter")
    expect(mode).to_contain_text("聊天")
    context.close()
    return {
        "pageErrors": page_errors,
        "consoleErrors": console_errors,
        "composerVisible": composer_visible,
        "headingOnScreen": heading_on_screen,
        "kitRemoved": kit_removed,
        "petHidden": pet_hidden,
        "attachInMenu": attach_in_menu,
        "keyboardStaysOnscreen": keyboard_stays_onscreen,
        "noMainToolGrid": no_main_tool_grid,
    }

result = {
    "viewports": {},
    "crossViewBrowser": {},
    "modals1024": {},
}

def launch_browser(p):
    launch_args = ["--disable-gpu", "--disable-crash-reporter", "--no-sandbox"]
    attempts = [
        {"headless": True, "channel": "chrome", "args": launch_args},
        {"headless": True, "channel": "chromium", "args": launch_args},
        {"headless": True, "args": launch_args},
    ]
    last_err = None
    for opts in attempts:
        try:
            return p.chromium.launch(**opts)
        except Exception as err:
            last_err = err
    raise last_err

with sync_playwright() as p:
    browser = launch_browser(p)
    try:
        # 1. Dual-viewport homepage mount & zero crash check
        result["viewports"]["1360x860"] = run_viewport_check(browser, 1360, 860)
        result["viewports"]["1024x680"] = run_viewport_check(browser, 1024, 680)
        result["viewports"]["390x844"] = run_viewport_check(browser, 390, 844)

        # Narrow project creation must return to the workspace with one initial thread.
        phone = browser.new_context(viewport={"width": 390, "height": 844})
        attach_dist_route(phone)
        pp = phone.new_page()
        pp.goto(origin + "/", wait_until="domcontentloaded", timeout=30000)
        pp.get_by_title("展开导航侧边栏").click()
        expect(pp.locator("#workspace-sidebar").get_by_text("ls-agent", exact=True)).to_be_visible()
        more = pp.get_by_role("button", name="更多", exact=True)
        more.click()
        extension = pp.get_by_role("menuitem", name="管理扩展", exact=True)
        extension.wait_for(state="visible", timeout=3000)
        fit = extension.evaluate("(e) => { const b=e.getBoundingClientRect(); return b.left>=0 && b.right<=innerWidth; }")
        more.click()
        pp.get_by_role("button", name="新建项目", exact=True).click()
        pp.get_by_placeholder("例如：订单微服务、Python LLM 学习").fill("Phone Project")
        pp.get_by_role("button", name="创建并进入对话").click()
        aside = pp.locator("aside").first
        aside.wait_for(state="hidden", timeout=3000)
        pp.get_by_title("展开导航侧边栏").click()
        result["mobileProject"] = {"oneSession": pp.get_by_test_id("project-sessions").get_by_text("新对话", exact=True).count() == 1, "toolboxFits": fit}
        pp.get_by_role("button", name="更多", exact=True).click()
        pp.get_by_role("menuitem", name="资料库", exact=True).click()
        pp.get_by_role("button", name="返回对话", exact=True).click()
        pp.get_by_role("heading", name="今天想改什么？").wait_for(state="visible", timeout=3000)
        phone.close()

        # 2. Cross-view Builtin Browser open check (Knowledge -> Toolbox -> Builtin Browser)
        ctx1 = browser.new_context(viewport={"width": 1360, "height": 860})
        attach_dist_route(ctx1)
        page = ctx1.new_page()
        cross_errors = []
        page.on("pageerror", lambda err: cross_errors.append(str(err)))
        page.goto(origin + "/", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_selector("textarea", timeout=15000)
        page.wait_for_timeout(400)

        page.get_by_role("button", name="更多", exact=True).click()
        page.get_by_role("menuitem", name="资料库", exact=True).click()
        page.get_by_role("button", name="搜索项目与对话").click()
        search = page.get_by_placeholder("搜索项目、对话或命令…")
        search.fill("浏览器")
        search.press("Enter")

        drawer_title = page.get_by_text("内置浏览器 · 实时预览与真实自动化测试")
        result["crossViewBrowser"] = {
            "pageErrors": cross_errors,
            "drawerVisible": drawer_title.first.is_visible() if drawer_title.count() > 0 else False,
            "composerRestored": page.locator("textarea").first.is_visible(),
        }
        ctx1.close()

        # 3. 1024x680 minimum window modal viewport fit check
        ctx2 = browser.new_context(viewport={"width": 1024, "height": 680})
        attach_dist_route(ctx2)
        page2 = ctx2.new_page()
        modal_errors = []
        page2.on("pageerror", lambda err: modal_errors.append(str(err)))
        page2.goto(origin + "/", wait_until="domcontentloaded", timeout=30000)
        page2.wait_for_selector("textarea", timeout=15000)
        page2.wait_for_timeout(400)

        editor = page2.get_by_role("textbox", name="消息")
        editor.fill("/team")
        editor.press("Enter")
        page2.get_by_role("dialog").wait_for()
        multi_dialog = page2.locator(".el-dialog:visible").first
        multi_box = multi_dialog.bounding_box() if multi_dialog.count() > 0 else None
        page2.locator(".el-dialog__headerbtn:visible").first.click()
        page2.wait_for_timeout(300)

        editor.fill("/office")
        editor.press("Enter")
        page2.get_by_role("dialog").wait_for()
        office_dialog = page2.locator(".el-dialog:visible").first
        office_box = office_dialog.bounding_box() if office_dialog.count() > 0 else None
        ctx2.close()

        result["modals1024"] = {
            "pageErrors": modal_errors,
            "multiEngineBox": multi_box,
            "officeStudioBox": office_box,
        }
    finally:
        browser.close()

print(json.dumps(result, ensure_ascii=False))
`;

test('T-004 / AC-1, AC-2, AC-5, AC-6: Real Chromium smoke test on built dist/ (zero homepage crash, cross-view browser drawer, 1024x680 modal fit)', async () => {
  assert.ok(fs.existsSync(path.join(DIST_DIR, 'index.html')), 'dist/index.html must exist (run npm run build first)');
  const pyBin = findPlaywrightPython();
  assert.ok(pyBin, 'Playwright Python runtime must be available for real browser smoke test');

  const stdout = execFileSync(pyBin, ['-c', PY_AUDIT_SCRIPT, DIST_DIR], {
    encoding: 'utf8',
    timeout: 90000,
  });
  const report = JSON.parse(stdout.trim());

  // AC-1: Both 1360x860 and 1024x680 mount cleanly with 0 crashes/errors
  for (const vp of ['1360x860', '1024x680']) {
    const vpRes = report.viewports[vp];
    assert.deepEqual(vpRes.pageErrors, [], `${vp} should have 0 pageerror crashes`);
    assert.deepEqual(vpRes.consoleErrors, [], `${vp} should have 0 ReferenceError/Vue unhandled warnings`);
    assert.equal(vpRes.composerVisible, true, `${vp} homepage textarea composer must be visible`);
    for (const key of ['headingOnScreen', 'kitRemoved', 'petHidden', 'attachInMenu', 'keyboardStaysOnscreen']) assert.equal(vpRes[key], true, `${vp}: ${key}`);
    assert.equal(vpRes.noMainToolGrid, true, `${vp} should not expose either legacy tool grid`);
  }

  // AC-2: Cross-view Builtin Browser opens cleanly from 资料库
  assert.deepEqual(report.crossViewBrowser.pageErrors, [], 'Cross-view browser switch should have 0 pageerror');
  assert.deepEqual(report.mobileProject, {oneSession:true, toolboxFits:true});
  assert.equal(report.crossViewBrowser.composerRestored, true, 'Switching to Builtin Browser must restore AssistantWorkspaceView');
  assert.equal(report.crossViewBrowser.drawerVisible, true, 'BuiltinBrowserDrawer must open visibly after cross-view click');

  // AC-5: 1024x680 modal viewport fit
  assert.deepEqual(report.modals1024.pageErrors, [], 'Opening modals at 1024x680 should have 0 pageerror');
  const multiBox = report.modals1024.multiEngineBox;
  assert.ok(multiBox, 'MultiEngineTeamModal dialog should be visible at 1024x680');
  assert.ok(multiBox.width <= 1024, `MultiEngineTeamModal width (${multiBox.width}) must fit <= 1024`);
  assert.ok(multiBox.height <= 680, `MultiEngineTeamModal height (${multiBox.height}) must fit <= 680`);
  assert.ok(multiBox.y + multiBox.height <= 680, `MultiEngineTeamModal bottom (${multiBox.y + multiBox.height}) must stay within 680px viewport`);

  const officeBox = report.modals1024.officeStudioBox;
  assert.ok(officeBox, 'OfficeStudioModal dialog should be visible at 1024x680');
  assert.ok(officeBox.width <= 1024, `OfficeStudioModal width (${officeBox.width}) must fit <= 1024`);
  assert.ok(officeBox.height <= 680, `OfficeStudioModal height (${officeBox.height}) must fit <= 680`);
  assert.ok(officeBox.y + officeBox.height <= 680, `OfficeStudioModal bottom (${officeBox.y + officeBox.height}) must stay within 680px viewport`);
});
