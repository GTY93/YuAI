import { describe, expect, it } from 'vitest'
import { renderMarkdown } from '@/lib/markdown'

describe('renderMarkdown 安全边界', () => {
  it('禁用原始 HTML，脚本不会进入输出', () => {
    const html = renderMarkdown(
      '<script>alert(1)</script>\n\n<img src=x onerror="alert(1)">\n\n<iframe src="https://evil.example"></iframe>',
    )
    // 原始标签只会作为纯文本转义输出，不会生成任何可执行元素
    expect(html).not.toContain('<script')
    expect(html).not.toContain('<iframe')
    expect(html).not.toContain('<img')
    expect(html).toContain('&lt;script&gt;')
    const host = document.createElement('div')
    host.innerHTML = html
    expect(host.querySelector('script, iframe, img, [onerror]')).toBeNull()
  })

  it('拒绝 javascript: 与 data: 链接', () => {
    const html = renderMarkdown('[点我](javascript:alert(1)) [数据](data:text/html;base64,PHNjcmlwdD4=)')
    // 不生成可点击链接，危险协议只作为普通文字保留
    expect(html).not.toContain('<a ')
    expect(html).not.toContain('href=')
    const host = document.createElement('div')
    host.innerHTML = html
    expect(host.querySelector('a')).toBeNull()
  })

  it('允许 https 外链并附加安全属性', () => {
    const html = renderMarkdown('[文档](https://example.com/docs)')
    expect(html).toContain('href="https://example.com/docs"')
    expect(html).toContain('data-external="1"')
    expect(html).toContain('rel="noopener noreferrer nofollow"')
  })

  it('默认阻止远程图片加载', () => {
    const html = renderMarkdown('![示意图](https://example.com/plan.png)')
    expect(html).not.toContain('<img')
    expect(html).toContain('远程图片已阻止加载')
    expect(html).toContain('example.com')
    expect(html).toContain('示意图')
  })

  it('用户开启远程图片后只加载 https 图片', () => {
    const allowed = renderMarkdown('![示意图](https://example.com/plan.png)', { allowRemoteImages: true })
    expect(allowed).toContain('<img')
    expect(allowed).toContain('src="https://example.com/plan.png"')
    expect(allowed).toContain('referrerpolicy="no-referrer"')

    // 开启远程图片后，http 明文图片仍然被拦截
    const httpBlocked = renderMarkdown('![明文](http://example.com/a.png)', { allowRemoteImages: true })
    expect(httpBlocked).not.toContain('<img')
    expect(httpBlocked).toContain('远程图片已阻止加载')
    expect(httpBlocked).toContain('example.com')

    // data: 图片在链接校验阶段就被拒绝，只会以纯文本形式出现，不会生成 img 元素
    const blocked = renderMarkdown('![内联](data:image/png;base64,AAAA)', { allowRemoteImages: true })
    expect(blocked).not.toContain('<img')
    expect(blocked).not.toContain('src="data:')
    expect(blocked).not.toContain('src="http://')
  })

  it('渲染代码块、语言标签与复制按钮', () => {
    const html = renderMarkdown('```ts\nconst answer: number = 42\n```')
    expect(html).toContain('class="code-block"')
    expect(html).toContain('data-lang="ts"')
    expect(html).toContain('class="code-lang">ts<')
    expect(html).toContain('data-copy')
    expect(html).toContain('hljs')
    expect(html).toContain('复制')
  })

  it('渲染表格并包裹横向滚动容器', () => {
    const html = renderMarkdown('| 列 | 值 |\n| --- | --- |\n| a | 1 |')
    expect(html).toContain('class="table-wrap"')
    expect(html).toContain('<table>')
    expect(html).toContain('<th>列</th>')
  })

  it('渲染行内公式与块级公式', () => {
    const inline = renderMarkdown('扫描行数 $R \\approx N \\times s$ 的结果')
    expect(inline).toContain('class="katex"')
    expect(inline).toContain('katex-html')

    const block = renderMarkdown('$$\n\\frac{1}{2}\n$$')
    expect(block).toContain('class="math-block"')
    expect(block).toContain('katex-display')
  })

  it('不会把价格写法误判为公式', () => {
    const html = renderMarkdown('价格是 $5 和 $12，共 $17。')
    expect(html).not.toContain('class="katex"')
    expect(html).toContain('$5')
  })
})
