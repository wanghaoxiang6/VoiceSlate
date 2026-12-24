import { describe, expect, it } from 'vitest'
import { detectCommandIntent } from '../nlpCommands'

describe('detectCommandIntent', () => {
  it('detects prompt requests phrased as next dialogue conversion', () => {
    expect(
      detectCommandIntent(
        '帮我把接下来的对话生成一个 prompt。我想创建一个用于给小学生改作业的软件，应该怎么样做？',
      ),
    ).toBe('prompt')
  })

  it('does not treat generated request blocks as new commands', () => {
    expect(
      detectCommandIntent(
        'Request Type: ask\n\nTask: 用户说“但是它还是没有理解到。” 请根据当前上下文分析可能指的是什么内容没有被理解。\nContext: 未提供具体上下文。\nScope: 分析用户指出的“不理解”的问题。',
      ),
    ).toBeNull()
  })

  it('does not trigger when prompt is only discussed', () => {
    expect(
      detectCommandIntent('我觉得这个 prompt 应该这样生成，但这句话其实不需要生成 prompt'),
    ).toBeNull()
  })

  it('treats 编译成 prompt as a prompt request instead of translation', () => {
    expect(
      detectCommandIntent('帮我把这段话编译成 prompt：给 Codex 一份排查登录失败的提示词'),
    ).toBe('prompt')
  })

  it('still treats prompt translation requests as translation', () => {
    expect(detectCommandIntent('帮我把这段 prompt 翻译成英文：修复设置页热键冲突')).toBe(
      'translate',
    )
  })

  it('detects popup answer phrasing as ask intent', () => {
    expect(detectCommandIntent('弹窗回答我：这段需求还缺什么')).toBe('ask')
  })

  it('detects exact screenshot commands', () => {
    expect(detectCommandIntent('帮我截个图')).toBe('screenshot')
    expect(detectCommandIntent('截图')).toBe('screenshot')
    expect(detectCommandIntent('截图。')).toBe('screenshot')
    expect(detectCommandIntent('请帮我截个图！')).toBe('screenshot')
  })

  it('does not treat discussion about screenshots as a command', () => {
    expect(detectCommandIntent('我刚才截图了，但现在不用再执行截图')).toBeNull()
  })

  it('does not treat screenshot bug reports as a command', () => {
    expect(detectCommandIntent('截图的位置也不对，比如说我选的是 B，结果出来的是 A')).toBeNull()
  })
})
