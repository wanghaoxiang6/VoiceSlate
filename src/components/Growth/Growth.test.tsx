import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen, fireEvent, waitFor, cleanup, act } from '@testing-library/react'
import { Growth, SourceTools } from './index'
import { useAppStore } from '../../stores/appStore'
const api = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn(), stop: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: api.invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen: api.listen }))
vi.mock('../../lib/tauri', () => ({
  isTauriRuntime: () => true,
  stopRecording: api.stop,
  abortRecording: async () => {},
}))
const row = {
  id: 9,
  at: '2026-01-01T10:00:00',
  app: '模拟文档',
  raw: '先访谈五位读者',
  corrected: '',
  polished: '访谈计划',
  note: {
    title: '访谈结果',
    reason: '了解需求',
    state: '待回顾',
    due: '2026-01-07',
    shown: '',
    tags: [],
    updates: [],
  },
}
const history = {
  id: 9,
  created_at: row.at,
  raw_text: row.raw,
  app_name: row.app,
  polished_text: row.polished,
  corrected_text: null,
}
const source = () =>
  render(
    <>
      <Growth />
      <SourceTools entry={history} refresh={async () => {}} />
    </>,
  )
type Cmd = { op: string; id?: number; enabled?: boolean; text?: string; state?: string }
let enabled = false
let calls: Cmd[] = []
beforeEach(() => {
  vi.resetAllMocks()
  enabled = false
  calls = []
  useAppStore.setState({ pipelineState: 'idle', history: [] })
  api.listen.mockResolvedValue(() => {})
  api.invoke.mockImplementation(async (cmd: string, input: { request: Cmd }) => {
    if (cmd !== 'growth_action') return
    const r = input.request
    calls.push(r)
    if (r.op === 'settings') enabled = !!r.enabled
    return {
      today: '2026-01-09',
      prefs: { enabled, private: false, paused: false, excluded: [], aliases: {}, keep: 0 },
      terms: [],
      entries: enabled ? [row] : [],
      count: 1,
      matches: 1,
      total: enabled ? 1 : 0,
      week: [],
      due: enabled ? row : null,
      follow: enabled ? [row] : [],
      names: [],
    }
  })
})
afterEach(() => cleanup())
describe('成长中心', () => {
  it('关闭时首页不追问', async () => {
    const { container } = render(<Growth home />)
    await waitFor(() => expect(calls.length).toBeGreaterThan(0))
    expect(container.textContent).toBe('')
    expect(calls.some((x) => x.op === 'seen')).toBe(false)
  })
  it('首次点击原话，需先授权再确认', async () => {
    source()
    fireEvent.click(screen.getByRole('button', { name: '以后问我' }))
    fireEvent.click(await screen.findByText('开启成长，再确认本条'))
    expect(calls.some((x) => x.op === 'track')).toBe(false)
    fireEvent.click(await screen.findByText('确认保存'))
    await waitFor(() => expect(calls.some((x) => x.op === 'track' && x.id === 9)).toBe(true))
  })
  it('说说进展只预览，确认才保存', async () => {
    enabled = true
    render(<Growth home />)
    fireEvent.click(await screen.findByRole('button', { name: '说说进展' }))
    const modal = await screen.findByRole('dialog')
    fireEvent.click(
      Array.from(modal.querySelectorAll('button')).find((b) => b.textContent === '说说进展')!,
    )
    const key = api.invoke.mock.calls.find((c) => c[0] === 'start_growth_note')![1].key
    const receive = api.listen.mock.calls[0][1]
    act(() => receive({ payload: { key: '其他', text: '旧任务' } }))
    expect(screen.queryByDisplayValue('旧任务')).toBeNull()
    act(() => receive({ payload: { key, text: '只聊了三位' } }))
    expect(await screen.findByDisplayValue('只聊了三位')).toBeTruthy()
    expect(calls.some((x) => x.op === 'answer')).toBe(false)
    fireEvent.click(screen.getByText('确认保存'))
    await waitFor(() =>
      expect(calls.find((x) => x.op === 'answer')).toMatchObject({
        text: '只聊了三位',
        state: '进行中',
        id: 9,
      }),
    )
  })
  it('没有开启成长也能打开备份与隐私', async () => {
    source()
    fireEvent.click(screen.getByText('备份与隐私'))
    expect(await screen.findByText('另存加密备份')).toBeInTheDocument()
    fireEvent.click(screen.getByText('另存加密备份'))
    expect(await screen.findByText(/两次密码须一致/)).toBeInTheDocument()
    expect(calls.some((x) => x.op === 'backup')).toBe(false)
  })
})
