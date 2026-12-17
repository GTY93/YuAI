// Markdown 渲染：禁用原始 HTML、仅允许安全链接、远程图片默认拦截、支持代码高亮、表格与公式。

import DOMPurify from 'dompurify'
import hljs from 'highlight.js/lib/common'
import katex from 'katex'
import MarkdownIt from 'markdown-it'

const md = new MarkdownIt({
  html: false,
  linkify: true,
  breaks: true,
  typographer: false,
})

// 只允许 http / https / mailto 链接，其余协议（javascript:、file: 等）直接拒绝
md.validateLink = (url: string) => /^(https?:|mailto:)/i.test(url.trim())

function escapeHtml(value: string): string {
  return md.utils.escapeHtml(value)
}

function highlight(code: string, lang: string): string {
  if (lang && hljs.getLanguage(lang)) {
    try {
      return hljs.highlight(code, { language: lang, ignoreIllegals: true }).value
    } catch {
      return escapeHtml(code)
    }
  }
  return escapeHtml(code)
}

md.renderer.rules.fence = (tokens, idx) => {
  const token = tokens[idx]
  const info = token.info ? md.utils.unescapeAll(token.info).trim() : ''
  const lang = (info.split(/\s+/g)[0] || '').toLowerCase()
  const label = lang || 'text'
  const highlighted = highlight(token.content, lang)
  return (
    `<div class="code-block" data-lang="${escapeHtml(label)}">` +
    `<div class="code-head"><span class="code-lang">${escapeHtml(label)}</span>` +
    `<button type="button" class="code-copy" data-copy aria-label="复制代码">复制</button></div>` +
    `<pre class="code-pre"><code class="hljs language-${escapeHtml(label)}">${highlighted}</code></pre>` +
    `</div>`
  )
}

// 块级公式 $$...$$（单行或多行）
function mathBlock(state: any, startLine: number, endLine: number, silent: boolean): boolean {
  const start = state.bMarks[startLine] + state.tShift[startLine]
  const max = state.eMarks[startLine]
  if (start + 2 > max || state.src.slice(start, start + 2) !== '$$') return false
  if (state.sCount[startLine] - state.blkIndent >= 4) return false
  if (silent) return true
  let line = startLine
  let content = ''
  let closed = false
  let first = true
  while (line < endLine) {
    const lineStart = state.bMarks[line] + state.tShift[line]
    const lineMax = state.eMarks[line]
    const text = state.src.slice(lineStart, lineMax)
    const body = first ? text.slice(2) : text
    first = false
    const trimmed = body.trim()
    if (trimmed.endsWith('$$')) {
      content += `\n${trimmed.slice(0, -2)}`
      closed = true
      line += 1
      break
    }
    content += `\n${body}`
    line += 1
  }
  if (!closed) return false
  const token = state.push('math_block', 'math', 0)
  token.block = true
  token.content = content.trim()
  token.map = [startLine, line]
  state.line = line
  return true
}

// 行内公式 $...$：要求 $ 后不是空格、$ 前不是空格、结尾 $ 后不紧跟数字，避免误伤价格写法
function mathInline(state: any, silent: boolean): boolean {
  const src: string = state.src
  const pos: number = state.pos
  const max: number = state.posMax
  if (src.charCodeAt(pos) !== 0x24) return false
  if (src.charCodeAt(pos + 1) === 0x24) return false
  let end = pos + 1
  while (end < max) {
    const code = src.charCodeAt(end)
    if (code === 0x5c) {
      end += 2
      continue
    }
    if (code === 0x24) break
    end += 1
  }
  if (end >= max) return false
  const content = src.slice(pos + 1, end)
  if (!content.trim()) return false
  if (/^\s/.test(content) || /\s$/.test(content)) return false
  if (/^\d+(\.\d+)?$/.test(content)) return false
  if (/\d/.test(src.charAt(end + 1))) return false
  if (!silent) {
    const token = state.push('math_inline', 'math', 0)
    token.markup = '$'
    token.content = content
  }
  state.pos = end + 1
  return true
}

md.block.ruler.after('blockquote', 'math_block', mathBlock, { alt: ['paragraph', 'reference', 'blockquote', 'list'] })
md.inline.ruler.after('backticks', 'math_inline', mathInline)

md.renderer.rules.math_inline = (tokens, idx) =>
  katex.renderToString(tokens[idx].content, { throwOnError: false, displayMode: false, strict: 'ignore' })

md.renderer.rules.math_block = (tokens, idx) =>
  `<div class="math-block">${katex.renderToString(tokens[idx].content, {
    throwOnError: false,
    displayMode: true,
    strict: 'ignore',
  })}</div>`

md.renderer.rules.table_open = () => '<div class="table-wrap"><table>'
md.renderer.rules.table_close = () => '</table></div>'

md.renderer.rules.link_open = (tokens, idx, options) => {
  const token = tokens[idx]
  token.attrSet('rel', 'noopener noreferrer nofollow')
  token.attrSet('data-external', '1')
  return md.renderer.renderToken(tokens, idx, options)
}

// 远程图片默认不加载：替换为说明文字，避免向第三方泄露 IP 与阅读行为
md.renderer.rules.image = (tokens, idx, _options, env) => {
  const token = tokens[idx]
  const src = token.attrGet('src') || ''
  const alt = token.content || ''
  const allowRemote = Boolean(env?.allowRemoteImages)
  const isHttps = /^https:\/\//i.test(src)
  const isRemote = /^https?:\/\//i.test(src)
  if (allowRemote && isHttps) {
    return `<img src="${escapeHtml(src)}" alt="${escapeHtml(alt)}" loading="lazy" referrerpolicy="no-referrer">`
  }
  let host = ''
  try {
    host = new URL(src).host
  } catch {
    host = ''
  }
  const label = isRemote
    ? `远程图片已阻止加载${host ? `（${host}）` : ''}`
    : '图片已阻止加载'
  return `<span class="img-blocked" title="在「设置 → 外观」中开启远程图片后才会加载">${escapeHtml(label)}${
    alt ? `：${escapeHtml(alt)}` : ''
  }</span>`
}

const SANITIZE_CONFIG = {
  FORBID_TAGS: ['style', 'form', 'input', 'textarea', 'select', 'option', 'iframe', 'object', 'embed', 'base', 'meta', 'link', 'audio', 'video', 'source'],
  FORBID_ATTR: ['srcset', 'action', 'formaction', 'background', 'ping'],
  ADD_ATTR: ['data-copy', 'data-external', 'data-lang', 'loading', 'referrerpolicy'],
  ALLOW_DATA_ATTR: true,
}

export interface RenderOptions {
  allowRemoteImages?: boolean
}

export function renderMarkdown(source: string, options: RenderOptions = {}): string {
  const raw = md.render(source ?? '', { allowRemoteImages: Boolean(options.allowRemoteImages) })
  return DOMPurify.sanitize(raw, SANITIZE_CONFIG) as unknown as string
}

export function plainTextOf(source: string): string {
  return source.replace(/```[\s\S]*?```/g, ' ').replace(/[*_`>#-]/g, ' ').replace(/\s+/g, ' ').trim()
}
