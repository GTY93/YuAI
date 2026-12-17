import asyncio
from playwright.async_api import async_playwright

OUT = '/workspace/YuAI/docs/screenshots'


async def open_page(browser, width=1240, height=800):
    page = await browser.new_page(viewport={'width': width, 'height': height}, device_scale_factor=1)
    errors = []
    page.on('console', lambda m: errors.append(f'{m.type}: {m.text}') if m.type == 'error' else None)
    page.on('pageerror', lambda e: errors.append(f'pageerror: {e}'))
    await page.goto('http://127.0.0.1:1420/', wait_until='networkidle')
    await page.wait_for_timeout(900)
    return page, errors


async def main():
    async with async_playwright() as p:
        browser = await p.chromium.launch()
        page, errors = await open_page(browser)

        # 01 主界面（深色），默认会话 c-1：代码块 + 表格 + 公式
        await page.screenshot(path=f'{OUT}/01-main-dark.png')

        # 03 空对话页：问候语与三个起点
        await page.get_by_role('button', name='新建对话').click()
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/03-greeting.png')

        # 12 长代码块：横向滚动，不撑破布局
        await page.get_by_role('button', name='流式请求的重试与超时').first.click()
        await page.wait_for_timeout(600)
        code = page.locator('.code-block').first
        await code.scroll_into_view_if_needed()
        await page.wait_for_timeout(400)
        box = await code.bounding_box()
        scroll_w = await code.evaluate("el => { const pre = el.querySelector('.code-pre'); return [pre.scrollWidth, pre.clientWidth] }")
        print('code block box:', box, 'scroll/client:', scroll_w)
        await page.screenshot(path=f'{OUT}/12-long-code.png')

        # 16 流式生成中：发送按钮变为停止
        await page.get_by_role('button', name='新建对话').click()
        await page.wait_for_timeout(400)
        await page.locator('.composer-input').fill('请用三点说明本地优先桌面应用的好处。')
        await page.locator('.composer-input').press('Enter')
        await page.wait_for_timeout(900)
        await page.screenshot(path=f'{OUT}/16-streaming-stop.png')
        print('stop visible:', await page.locator('.send-btn.stop').count())
        await page.locator('.send-btn.stop').click()
        await page.wait_for_timeout(700)

        # 18 模型下拉
        await page.get_by_role('button', name='检查 YuNote 运行状态').first.click()
        await page.wait_for_timeout(500)
        await page.locator('.model-trigger').click()
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/18-model-menu.png')
        # 20 切换服务商确认
        await page.locator('.model-row', has_text='qwen3-32b').click()
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/20-switch-provider.png')
        await page.get_by_role('button', name='取消').click()
        await page.wait_for_timeout(400)

        # 19 单条回答的用量详情
        await page.evaluate("document.querySelector('.chat-scroll').scrollTo(0, 99999)")
        await page.wait_for_timeout(300)
        await page.locator('.msg.assistant .usage-chip').last.click()
        await page.wait_for_timeout(400)
        await page.evaluate("document.querySelector('.chat-scroll').scrollTo(0, 99999)")
        await page.wait_for_timeout(300)
        await page.screenshot(path=f'{OUT}/19-usage-popover.png')
        await page.locator('.msg.assistant .usage-chip').last.click()
        await page.wait_for_timeout(200)

        # 17 失败恢复：错误卡片 + 重试
        await page.get_by_role('button', name='周报提纲').first.click()
        await page.wait_for_timeout(600)
        await page.evaluate("document.querySelector('.chat-scroll').scrollTo(0, 99999)")
        await page.wait_for_timeout(300)
        await page.screenshot(path=f'{OUT}/17-error-recovery.png')

        # 设置各分组
        await page.get_by_role('button', name='设置', exact=True).click()
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/04-settings-providers.png')
        await page.get_by_role('button', name='添加服务商').click()
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/05-settings-provider-form.png')
        await page.get_by_role('button', name='返回列表').click()
        await page.wait_for_timeout(300)
        for tab, name in [('对话', '06-settings-chat'), ('外观', '07-settings-appearance'), ('网络', '08-settings-network'), ('数据与隐私', '09-settings-data'), ('关于', '10-settings-about')]:
            await page.get_by_role('button', name=tab, exact=True).click()
            await page.wait_for_timeout(350)
            await page.screenshot(path=f'{OUT}/{name}.png')
            if tab == '数据与隐私':
                await page.get_by_role('button', name='查看用量统计').click()
                await page.wait_for_timeout(900)
                await page.screenshot(path=f'{OUT}/11-usage.png')
                await page.keyboard.press('Escape')
                await page.wait_for_timeout(400)
        await page.keyboard.press('Escape')
        await page.wait_for_timeout(500)

        # 02 浅色主题主界面
        await page.get_by_role('button', name='切换到浅色外观').click()
        await page.wait_for_timeout(600)
        await page.get_by_role('button', name='检查 YuNote 运行状态').first.click()
        await page.wait_for_timeout(600)
        await page.evaluate("document.querySelector('.chat-scroll').scrollTo(0, 0)")
        await page.wait_for_timeout(300)
        await page.screenshot(path=f'{OUT}/02-main-light.png')

        # 13 / 14 窄窗口（820×620）与抽屉
        await page.set_viewport_size({'width': 820, 'height': 620})
        await page.wait_for_timeout(600)
        await page.screenshot(path=f'{OUT}/13-narrow-820x620.png')
        await page.get_by_role('button', name='打开对话列表').click()
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/14-narrow-drawer.png')
        await page.keyboard.press('Escape')
        await page.wait_for_timeout(400)

        # 15 未配置服务商：连接你的第一个模型
        await page.set_viewport_size({'width': 1240, 'height': 800})
        await page.wait_for_timeout(400)
        await page.get_by_role('button', name='设置', exact=True).click()
        await page.wait_for_timeout(500)
        await page.get_by_role('button', name='数据与隐私').click()
        await page.wait_for_timeout(400)
        await page.get_by_role('button', name='清空数据').click()
        await page.wait_for_timeout(500)
        await page.get_by_role('button', name='清空全部数据').click()
        await page.wait_for_timeout(800)
        await page.keyboard.press('Escape')
        await page.wait_for_timeout(500)
        await page.screenshot(path=f'{OUT}/15-connect-empty.png')

        print('errors:', errors[:20])
        await browser.close()


asyncio.run(main())
