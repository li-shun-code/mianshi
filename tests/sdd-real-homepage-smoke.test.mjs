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
from playwright.sync_api import sync_playwright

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
    composer_visible = page.locator("textarea").first.is_visible()
    workbench_btn_visible = page.get_by_text("工作台工具").first.is_visible()
    context.close()
    return {
        "pageErrors": page_errors,
        "consoleErrors": console_errors,
        "composerVisible": composer_visible,
        "workbenchBtnVisible": workbench_btn_visible,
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

        # 2. Cross-view Builtin Browser open check (Knowledge -> Toolbox -> Builtin Browser)
        ctx1 = browser.new_context(viewport={"width": 1360, "height": 860})
        attach_dist_route(ctx1)
        page = ctx1.new_page()
        cross_errors = []
        page.on("pageerror", lambda err: cross_errors.append(str(err)))
        page.goto(origin + "/", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_selector("textarea", timeout=15000)
        page.wait_for_timeout(400)

        page.locator("button", has_text="资料库").first.click()
        page.wait_for_timeout(450)
        page.locator("button", has_text="工具箱与扩展").first.click()
        page.wait_for_timeout(300)
        page.locator("button", has_text="内置浏览器").first.click()
        page.wait_for_timeout(650)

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

        page2.get_by_text("工作台工具").first.click()
        page2.wait_for_timeout(250)
        page2.get_by_text("多引擎协同", exact=True).first.click()
        page2.wait_for_timeout(450)
        multi_dialog = page2.locator(".el-dialog:visible").first
        multi_box = multi_dialog.bounding_box() if multi_dialog.count() > 0 else None
        page2.locator(".el-dialog__headerbtn:visible").first.click()
        page2.wait_for_timeout(300)

        page2.get_by_text("工作台工具").first.click()
        page2.wait_for_timeout(250)
        page2.get_by_text("办公文档工坊", exact=True).first.click()
        page2.wait_for_timeout(450)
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
    assert.equal(vpRes.workbenchBtnVisible, true, `${vp} homepage 工作台工具 button must be visible`);
  }

  // AC-2: Cross-view Builtin Browser opens cleanly from 资料库
  assert.deepEqual(report.crossViewBrowser.pageErrors, [], 'Cross-view browser switch should have 0 pageerror');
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
