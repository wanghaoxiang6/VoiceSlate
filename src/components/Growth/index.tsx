import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import {
  BookOpen,
  ChevronRight,
  Clock3,
  History as HistoryIcon,
  LockKeyhole,
  Mic,
  ShieldCheck,
  Sprout,
  X,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { abortRecording, isTauriRuntime, stopRecording } from '../../lib/tauri'
import { toast } from '../Toast'
import './growth.css'

type Choice = {
  id: number
  raw: string
  at: string
  app: string
  polished: string
  corrected?: string
  note: Note
}
type Note = {
  title: string
  reason: string
  due: string
  state: string
  shown: string
  tags: string[]
  hidden: string[]
  updates: { key: string; at: string; text: string; state: string }[]
}
type Prefs = {
  enabled: boolean
  future: boolean
  paused: boolean
  private: boolean
  excluded: string[]
  aliases: Record<string, string[]>
  keep: number
}
type Board = {
  prefs: Prefs
  count: number
  last: string
  failed: string
  total: number
  today: string
  matches: number
  selected: number[]
  excluded: number[]
  due?: Choice
  follow: Choice[]
  entries: Choice[]
  week: { id: number; label: string; text: string; topic?: string }[]
  terms: { name: string; count: number; days: number; recent: number; before: number }[]
  period?: {
    from: string
    last: string
    mid: string
    start: string
    sizes: number[]
    enough: boolean
  }
}
type Input = Record<string, unknown>
type Report = {
  count: number
  token?: string
  names?: string[]
  date?: string
  first?: string
  latest?: string
}
type Dest = { tab: number; row?: Choice; action?: string }
type Filter = { query: string; exact: boolean; offset: number; focus: number }
const empty: Filter = { query: '', exact: false, offset: 0, focus: 0 }
const tabs = ['后来呢？', '主题时间线', '每周回顾', '资料与隐私']
const icons = [Clock3, HistoryIcon, BookOpen, ShieldCheck]
const call = <T,>(request: Input) => invoke<T>('growth_action', { request })
const dot = (n: number) => {
  const d = new Date()
  d.setDate(d.getDate() + n)
  return [
    d.getFullYear(),
    String(d.getMonth() + 1).padStart(2, '0'),
    String(d.getDate()).padStart(2, '0'),
  ].join('-')
}
const split = (v: string) =>
  Array.from(
    new Set(
      v
        .split(/[，,、\n]/)
        .map((t) => t.trim())
        .filter(Boolean),
    ),
  )
const fmt = (v?: string) => (v ? v.replace('T', ' ').slice(0, 16) : '暂无')
const short = (v: string, n = 80) => (v.length > n ? v.slice(0, n) + '…' : v)
const err = (e: unknown) => toast.error(String(e))
function versions(row: Choice) {
  return (
    <details className="vs-versions">
      <summary>查看原话与修订</summary>
      {['首次识别 · 可能有听错', '整理稿', '我的修订'].map((label, i) => (
        <div key={i}>
          <small>{label}</small>
          <p>{[row.raw, row.polished, row.corrected][i] || '暂无此版本'}</p>
        </div>
      ))}
    </details>
  )
}

export function Growth({
  home = false,
  refresh,
}: {
  home?: boolean
  refresh?: () => Promise<void>
}) {
  const history = useAppStore((s) => s.history)
  const state = useAppStore((s) => s.pipelineState)
  const [data, setData] = useState<Board>()
  const [opened, open] = useState(false)
  const [tab, setTab] = useState(0)
  const [filter, setFilter] = useState<Filter>(empty)
  const [target, setTarget] = useState<Choice>()
  const [mode, setMode] = useState('')
  const [working, busy] = useState(false)
  const [msg, message] = useState('')
  const [query, type] = useState('')
  const [title, name] = useState('')
  const [reason, why] = useState('')
  const [date, when] = useState(dot(7))
  const [answer, write] = useState('')
  const [status, choose] = useState('进行中')
  const [recording, record] = useState(false)
  const voice = useRef('')
  const key = useRef('')
  const seq = useRef(0)
  const read = async (q = filter) => {
    const token = ++seq.current
    const b = await call<Board>({ op: !opened ? (home ? 'home' : 'info') : 'board', ...q })
    if (token === seq.current) setData(b)
  }
  useEffect(() => {
    if (!isTauriRuntime()) return
    let active = true
    const run = () => {
      if (active && state === 'idle')
        void read().catch((e) => {
          if (opened) message(String(e))
        })
    }
    run()
    window.addEventListener('vs-growth-change', run)
    const interval = window.setInterval(() => {
      if (!document.hidden && home && !opened) run()
    }, 120000)
    return () => {
      active = false
      window.removeEventListener('vs-growth-change', run)
      ++seq.current
      window.clearInterval(interval)
    }
  }, [history[0]?.id, history[0]?.corrected_at, history.length, state, filter, opened])
  useEffect(() => {
    if (!isTauriRuntime() || !opened || mode !== 'answer') return
    let active = true
    const l = listen<{ key: string; text: string }>(
      'growth:preview',
      ({ payload }) => {
        if (!active || !voice.current || payload.key !== voice.current) return
        voice.current = ''
        record(false)
        if (payload.text.trim()) write((x) => (x ? x + '\n' + payload.text : payload.text))
        else message('没有收到文字，可以重新说或直接打字。')
      },
      { target: 'main' },
    ).catch(() => {
      message('无法启动语音预览，可以直接打字。')
      return () => {}
    })
    return () => {
      active = false
      void l.then((un) => un())
      if (voice.current && useAppStore.getState().pipelineState === 'recording')
        void invoke('cancel_growth_note', { key: voice.current }).catch(() => {})
    }
  }, [opened, mode])
  useEffect(() => {
    if (state === 'idle' && recording) {
      record(false)
      const current = voice.current
      window.setTimeout(() => {
        if (voice.current === current && useAppStore.getState().pipelineState === 'idle')
          voice.current = ''
      }, 500)
    }
  }, [state])
  const due = data?.due
  const seen = useRef('')
  useEffect(() => {
    if (!home || !due || state !== 'idle' || opened || !data || due.note.shown === data.today)
      return
    const token = due.id + '-' + data.today
    const mark = () => {
      if (!document.hidden && seen.current !== token) {
        seen.current = token
        void call({ op: 'seen', id: due.id }).catch(() => {
          seen.current = ''
        })
      }
    }
    mark()
    document.addEventListener('visibilitychange', mark)
    return () => document.removeEventListener('visibilitychange', mark)
  }, [home, due?.id, state, opened, data?.today])
  const reset = () => {
    setTarget(undefined)
    setMode('')
    message('')
    write('')
    why('')
    name('')
    choose('进行中')
    when(dot(7))
    key.current = crypto.randomUUID()
  }
  const go = ({ tab, row, action }: Dest) => {
    reset()
    open(true)
    setTab(tab)
    type('')
    setFilter(empty)
    if (row) {
      setTarget(row)
      setMode(action || 'track')
      name(row.note.title || short(row.corrected || row.raw, 44))
      why(row.note.reason || '')
      if (action === 'track' && row.note.due) when(row.note.due)
    }
  }
  const close = () => {
    if (working || recording) return
    voice.current = ''
    open(false)
    reset()
    setFilter(empty)
  }
  const focus = (id: number) => {
    go({ tab: 1 })
    setFilter({ ...empty, focus: id })
  }
  useEffect(() => {
    if (home) return
    const onOpen = (evt: Event) => {
      const e = (evt as CustomEvent<Choice>).detail
      void call<Board>({ op: 'board', focus: e.id })
        .then((b) => {
          setData(b)
          go({ tab: 0, row: b.follow.find((r) => r.id === e.id) || e, action: 'track' })
        })
        .catch(err)
    }
    document.addEventListener('vs-growth-open', onOpen)
    return () => document.removeEventListener('vs-growth-open', onOpen)
  }, [home, data])
  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (opened && e.key === 'Escape') {
        e.stopPropagation()
        close()
      }
    }
    window.addEventListener('keydown', esc, true)
    return () => window.removeEventListener('keydown', esc, true)
  }, [opened, working, recording])
  const mutate = async (a: Input, info = '已保存') => {
    if (working) return
    busy(true)
    message('')
    try {
      await call(a)
      reset()
      const q = [
        'track',
        'answer',
        'remove',
        'exclude',
        'tag',
        'unlink',
        'forget',
        'range',
      ].includes(String(a.op))
        ? empty
        : filter
      if (q === empty) {
        setFilter(q)
        type('')
      }
      await read(q)
      if (['remove', 'exclude', 'settings'].includes(String(a.op))) await refresh?.()
      if (a.op === 'track' || a.op === 'answer') setTab(0)
      if (a.op === 'range') setTab(1)
      message(info)
    } catch (e) {
      message('未完成&emsp;' + String(e))
    } finally {
      busy(false)
    }
  }

  const p = data?.prefs
  const search = (q: string, exact = false) => {
    type(q)
    setFilter({ ...empty, query: q, exact })
  }
  const speak = async () => {
    if (recording) {
      try {
        await stopRecording()
      } catch (e) {
        message(String(e))
        record(false)
      }
      return
    }
    if (state !== 'idle') return
    voice.current = crypto.randomUUID()
    record(true)
    message('')
    try {
      await invoke('start_growth_note', { key: voice.current })
    } catch (e) {
      record(false)
      voice.current = ''
      message(String(e))
    }
  }
  const action = (r: Choice, op: string) => {
    go({ tab: tab === 1 ? 1 : 0, row: r, action: op })
    if (op === 'tag') name('')
  }
  const review = (r: Choice) => {
    const n = r.note
    return (
      <article key={r.id} className="vs-item">
        <div className="vs-line">
          <small>
            {fmt(r.at)}&emsp;{r.app}
          </small>
          {n.state && (
            <span className="vs-badge">
              {n.state}
              {n.due ? ' · ' + n.due : ''}
            </span>
          )}
        </div>
        {n.title && <h3>{n.title}</h3>}
        <p className="vs-quote">{short(r.corrected || r.raw || '无首次识别文字', 180)}</p>
        {n.reason && <p>当时的理由&emsp;{n.reason}</p>}
        {versions(r)}
        {n.tags.length > 0 && (
          <div className="vs-tags">
            {n.tags.map((t) => (
              <button
                key={t}
                onClick={() => {
                  setTab(1)
                  search(t, true)
                }}
              >
                {t}
              </button>
            ))}
          </div>
        )}
        {n.updates.map((u) => (
          <div className="vs-step" key={u.key}>
            <small>
              {fmt(u.at)}&emsp;{u.state}
            </small>
            <p>{u.text}</p>
          </div>
        ))}
        <div className="vs-actions">
          {n.title ? (
            <>
              <button className="primary" onClick={() => action(r, 'answer')}>
                补充进展
              </button>
              <button onClick={() => action(r, 'track')}>编辑回顾</button>
              {n.due && (
                <>
                  <button onClick={() => action(r, 'later')}>过几天</button>
                  <button onClick={() => mutate({ op: 'mute', id: r.id }, '这件事不再提醒')}>
                    不再问
                  </button>
                </>
              )}
              <button
                onClick={() => {
                  if (confirm('移除这件事及其后续？原始记录保留。'))
                    void mutate({ op: 'forget', id: r.id }, '已移除回顾')
                }}
              >
                移除回顾
              </button>
            </>
          ) : (
            <button onClick={() => action(r, 'track')}>以后问我</button>
          )}
          <button onClick={() => action(r, 'tag')}>关联主题</button>
          {filter.query && (
            <button
              onClick={() => mutate({ op: 'unlink', id: r.id, title: filter.query }, '已解除关联')}
            >
              这条无关
            </button>
          )}
          <button
            onClick={() => {
              if (confirm('从分析中移除，并清除相关的追问和进展？历史原文保留。'))
                void mutate({ op: 'exclude', id: r.id }, '已排除')
            }}
          >
            不参与分析
          </button>
        </div>
      </article>
    )
  }
  const editing = target && (
    <article className="vs-item">
      <small>
        {fmt(target.at)} · {target.app}
      </small>
      <p className="vs-quote">{short(target.corrected || target.raw, 200)}</p>
      {versions(target)}
      {mode === 'track' && (
        <>
          <h3>以后问我</h3>
          <p>只记录你亲自确认的事。保存后，这条原话会加入本机成长记录。</p>
          <label>
            想回顾什么？
            <input value={title} maxLength={120} onChange={(e) => name(e.target.value)} />
          </label>
          <label>
            为什么做这个决定？（选填）
            <textarea
              value={reason}
              onChange={(e) => why(e.target.value)}
              placeholder="留下一句当时的理由"
            />
          </label>
        </>
      )}
      {mode === 'tag' && (
        <label>
          关联到哪个主题？
          <input
            autoFocus
            value={title}
            onChange={(e) => name(e.target.value)}
            placeholder="例如，我的第一本书"
          />
        </label>
      )}
      {['track', 'later'].includes(mode) && (
        <label>
          下次回顾时间
          <input type="date" value={date} min={dot(0)} onChange={(e) => when(e.target.value)} />
        </label>
      )}
      {mode === 'answer' && (
        <>
          <h3>后来呢？</h3>
          <p>{target.note.title}</p>
          <label>
            进展预览 · 确认后才保存
            <textarea
              autoFocus
              rows={4}
              placeholder="发生了什么？也可以用语音补充。"
              value={answer}
              onChange={(e) => write(e.target.value)}
            />
          </label>
          <div className="vs-actions">
            <button disabled={recording ? state !== 'recording' : state !== 'idle'} onClick={speak}>
              <Mic size={15} />
              {recording ? '停止并预览' : '说说进展'}
            </button>
            <select aria-label="进展状态" value={status} onChange={(e) => choose(e.target.value)}>
              {['进行中', '已完成', '改主意', '暂时搁置'].map((s) => (
                <option key={s}>{s}</option>
              ))}
            </select>
          </div>
          <small>沿用你的语音识别服务，不会粘贴到其他窗口。选“进行中”会在一周后再问。</small>
        </>
      )}
      <div className="vs-actions">
        <button
          className="primary"
          disabled={
            working ||
            recording ||
            state !== 'idle' ||
            (mode === 'answer' ? !answer.trim() : mode === 'later' ? !date : !title.trim())
          }
          onClick={() =>
            mutate({
              id: target.id,
              op: mode,
              title,
              reason,
              due: date,
              text: answer,
              state: status,
              key: key.current,
            })
          }
        >
          确认保存
        </button>
        <button
          disabled={working}
          onClick={() => {
            if (recording) void abortRecording().catch(err)
            voice.current = ''
            record(false)
            reset()
          }}
        >
          取消
        </button>
      </div>
    </article>
  )
  const weekly = (
    <>
      {!data?.week.length ? (
        <p className="vs-empty">这一周还没有足够的材料。记录会留在时间线上，等有了新进展再回来。</p>
      ) : (
        data.week.map((w, i) => (
          <button
            className="vs-report"
            key={i}
            onClick={() => {
              if (w.topic) {
                go({ tab: 1 })
                search(w.topic, true)
              } else focus(w.id)
            }}
          >
            <small>{w.label}</small>
            <span>{short(w.text, 100)}</span>
            <ChevronRight size={16} />
          </button>
        ))
      )}
    </>
  )
  const start = (
    <article className="vs-item">
      <Sprout size={28} />
      <h3>给今天的想法留一个下文</h3>
      <p>
        选择值得回顾的一句话，过几天再来看看。主题、进展和周回顾在本机整理。成长功能不会额外上传历史，语音识别与原有润色仍沿用当前设置。
      </p>
      <p>开启不会自动分析全部过去的内容。可逐条选择，随时关闭。</p>
      <button className="primary" onClick={enable}>
        {target ? '开启成长，再确认本条' : '开启个人成长'}
      </button>
    </article>
  )
  const timeline = data && (
    <>
      <form
        className="vs-actions"
        onSubmit={(e) => {
          e.preventDefault()
          search(query)
        }}
      >
        <input
          placeholder="搜索已加入成长的原话、项目或主题"
          value={query}
          onChange={(e) => type(e.target.value)}
        />
        <button className="primary">查找</button>
        <button type="button" onClick={() => search('')}>
          全部
        </button>
      </form>
      <div className="vs-line">
        <h3>{filter.focus ? '查看出处' : filter.query ? '相关记录' : '我的关注'}</h3>
        <small>{data.matches} 条记录</small>
      </div>
      <div className="vs-tags">
        {data.terms.slice(0, 12).map((t) => (
          <button
            className={filter.query === t.name ? 'chosen' : ''}
            key={t.name}
            onClick={() => search(t.name, true)}
          >
            {t.name}{' '}
            <small>
              {t.count} 条 · {t.days} 天
            </small>
          </button>
        ))}
      </div>
      {data.period && (
        <Trends data={data} filter={filter} setTopic={(q) => search(q, true)} save={mutate} />
      )}
      {data.entries.map(review)}
      {!data.entries.length && (
        <p className="vs-empty">
          这里暂时没有记录。可以在历史页点“以后问我”，或者在资料与隐私中选择日期加入。
        </p>
      )}
      {data.matches > 25 && (
        <div className="vs-actions">
          <button
            disabled={!filter.offset}
            onClick={() => setFilter({ ...filter, offset: filter.offset - 25 })}
          >
            上一页
          </button>
          <span>
            {Math.floor(filter.offset / 25) + 1} / {Math.ceil(data.matches / 25)}
          </span>
          <button
            disabled={filter.offset + 25 >= data.matches}
            onClick={() => setFilter({ ...filter, offset: filter.offset + 25 })}
          >
            下一页
          </button>
        </div>
      )}
    </>
  )
  async function enable() {
    busy(true)
    try {
      await call({ op: 'settings', enabled: true })
      await read()
    } catch (e) {
      message(String(e))
    } finally {
      busy(false)
    }
  }
  const onHome = home && p?.enabled && state === 'idle' && (
    <section className="vs-growth vs-home">
      <div className="vs-line">
        <h3>
          <Sprout size={18} /> {due ? '后来呢？' : '我的成长'}
        </h3>
        <button onClick={() => go({ tab: 2 })}>
          每周回顾 <ChevronRight size={15} />
        </button>
      </div>
      {due ? (
        <>
          <p>{due.note.title}</p>
          <small>
            {fmt(due.at)}&emsp;{short(due.raw, 80)}
          </small>
          <div className="vs-actions">
            <button className="primary" onClick={() => action(due, 'answer')}>
              说说进展
            </button>
            <button onClick={() => focus(due.id)}>查看原话</button>
            <button onClick={() => action(due, 'later')}>过几天</button>
            <button onClick={() => mutate({ op: 'mute', id: due.id })}>不再问</button>
          </div>
        </>
      ) : (
        <div className="vs-line">
          <p>
            {data?.total
              ? '已留下 ' + data.total + ' 条成长记录'
              : '在历史记录中选择值得回顾的一句话。'}
          </p>
          <button onClick={() => go({ tab: 1 })}>主题时间线</button>
        </div>
      )}
    </section>
  )
  return (
    <>
      {onHome}
      {!home && (
        <div className="vs-growth vs-actions compact">
          <button onClick={() => go({ tab: 3 })}>
            <LockKeyhole size={14} />
            {p?.private ? '仅输入中' : data?.failed ? '备份异常' : '备份与隐私'}
          </button>
          <button className="primary" onClick={() => go({ tab: 0 })}>
            <Sprout size={15} />
            我的成长
          </button>
        </div>
      )}
      {opened &&
        createPortal(
          <div
            className="vs-overlay vs-growth"
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) close()
            }}
          >
            <div role="dialog" aria-modal="true" aria-label="我的成长" className="vs-shell">
              <div className="vs-head vs-line">
                <h2>
                  <Sprout size={21} />
                  我的成长
                </h2>
                <button aria-label="关闭成长窗口" onClick={close} disabled={recording || working}>
                  <X size={18} />
                </button>
              </div>
              <nav>
                {tabs.map((t, i) => {
                  const Icon = icons[i]
                  return (
                    <button
                      disabled={recording || working}
                      className={tab === i ? 'chosen' : ''}
                      onClick={() => go({ tab: i })}
                      key={t}
                    >
                      <Icon size={15} />
                      {t}
                    </button>
                  )
                })}
              </nav>
              {msg && (
                <div role="status" className="vs-message">
                  {msg}
                </div>
              )}
              <div
                className="vs-body"
                key={tab + mode + filter.offset + filter.focus + filter.query}
              >
                {!data ? (
                  <p>正在读取本机资料…</p>
                ) : tab === 3 ? (
                  <Settings
                    data={data}
                    save={mutate}
                    reload={async () => {
                      await read()
                      await refresh?.()
                    }}
                    busy={busy}
                    locked={working}
                  />
                ) : !p?.enabled ? (
                  start
                ) : editing ? (
                  editing
                ) : tab === 0 ? (
                  <>
                    <div className="vs-line">
                      <h3>值得再看看的事</h3>
                      <small>本人确认 · {data.follow.length} 件</small>
                    </div>
                    {data.follow.length === 0 ? (
                      <div className="vs-item">
                        <p>还没有设置回顾。去历史记录，找到一句值得记住的话，点击“以后问我”。</p>
                        <div className="vs-actions">
                          <button onClick={close}>返回</button>
                          <button onClick={() => go({ tab: 3 })}>按日期选择</button>
                        </div>
                      </div>
                    ) : (
                      data.follow.map(review)
                    )}
                  </>
                ) : tab === 1 ? (
                  timeline
                ) : (
                  <>
                    <h3>最近七天</h3>
                    <p>
                      {data.period?.start} 至 {data.today} · 点击查看出处
                    </p>
                    {weekly}
                  </>
                )}
              </div>
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}

type Change = (a: Input, msg?: string) => Promise<void>
function Trends({
  data,
  filter,
  setTopic,
  save,
}: {
  data: Board
  filter: Filter
  setTopic: (s: string) => void
  save: Change
}) {
  const [main, rename] = useState(filter.query)
  const [alias, edit] = useState((data.prefs.aliases[filter.query] || []).join('，'))
  const period = data.period!
  const t = data.terms.find((t) => t.name.toLowerCase() === filter.query.toLowerCase())
  return (
    <div>
      {t && (
        <div className="vs-item">
          <h3>{t.name} · 近 30 天与前 30 天</h3>
          {[t.recent, t.before].map((n, i) => (
            <div key={i} className="vs-line">
              <small>
                {i ? period.from : period.mid} 至 {i ? period.last : data.today}
              </small>
              <span>
                {n} / {period.sizes[i]} 条&emsp;
                {period.sizes[i] ? ((n / period.sizes[i]) * 100).toFixed(1) + '%' : '—'}
              </span>
            </div>
          ))}
          <small>
            {!period.enough
              ? '样本还少，暂不判断趋势。'
              : !t.before
                ? '上期没有记录。'
                : '按涉及的记录去重，同一段反复说也只计一条。'}
          </small>
        </div>
      )}
      <details className="vs-versions">
        <summary>合并同义词或拆分</summary>
        <p>例如主词用“读者”，别名填“读者群，订阅者”。清空别名可拆分。</p>
        <div className="vs-actions">
          <input placeholder="主词" value={main} onChange={(e) => rename(e.target.value)} />
          <input
            placeholder="别名，逗号分隔"
            value={alias}
            onChange={(e) => edit(e.target.value)}
          />
          <button
            disabled={!main.trim()}
            onClick={() =>
              void save({
                op: 'alias',
                title: main.trim(),
                aliases: split(alias).filter((a) => a !== main.trim()),
              }).then(() => setTopic(main.trim()))
            }
          >
            应用
          </button>
        </div>
        {Object.entries(data.prefs.aliases).map(([k, arr]) => (
          <button
            key={k}
            onClick={() => {
              rename(k)
              edit(arr.join('，'))
            }}
          >
            {k} · {arr.join('、')}
          </button>
        ))}
      </details>
    </div>
  )
}

function Settings({
  data,
  save,
  reload,
  busy,
  locked,
}: {
  data: Board
  save: Change
  reload: () => Promise<void>
  busy: (b: boolean) => void
  locked: boolean
}) {
  const p = data.prefs
  const [from, start] = useState(dot(-6)),
    [to, end] = useState(dot(0))
  const [apps, set] = useState(p.excluded.join('，'))
  const [pass, password] = useState(''),
    [check, repeat] = useState('')
  const [names, list] = useState<string[]>([]),
    [preview, show] = useState<Report>()
  const [notice, say] = useState('')
  const change = (args: Input) => save({ op: 'settings', ...args })
  const backups = () =>
    call<Report>({ op: 'backups' })
      .then((r) => list(r.names || []))
      .catch(err)
  useEffect(() => {
    void backups()
  }, [])
  const file = async (op: string, more: Input = {}) => {
    if (locked) return
    if (op === 'backup' && (pass.length < 10 || pass !== check)) {
      say('两次密码须一致，至少 10 个字符。')
      return
    }
    if (
      op === 'export' &&
      !confirm('导出为可阅读的 JSON，包含原话、修订、记忆和进展。文件未加密，请保管好。')
    )
      return
    if (
      op === 'restore' &&
      !confirm(
        '仅补入缺少的记录。已有内容不会覆盖。本机删除清单以外的删除无法核对，请确认来源可靠。',
      )
    )
      return
    busy(true)
    say('正在处理，请稍等…')
    try {
      const r = await call<Report>({ op, password: pass, ...more })
      if (r.token) {
        show(r)
        say('仅预览，还没有更改资料。')
      } else {
        show(undefined)
        say(
          (op === 'backup' ? '已验证并保存备份' : op === 'restore' ? '已补入' : '已导出') +
            ' · ' +
            r.count +
            ' 条',
        )
        password('')
        repeat('')
        await reload()
        await backups()
      }
    } catch (e) {
      say(String(e))
      show(undefined)
    } finally {
      busy(false)
    }
  }
  return (
    <>
      <article className="vs-item">
        <h3>本机资料 · {data.count} 条</h3>
        <label className="vs-check">
          <input
            type="checkbox"
            checked={p.private}
            onChange={(e) => change({ private: e.target.checked })}
          />
          仅输入，不保存接下来的听写
        </label>
        <p>开启期间不进历史、记忆和成长回顾。识别与润色仍使用当前服务。关闭后恢复保存。</p>
        <label>
          不记录这些应用（按历史中显示的应用名，用逗号分隔）
          <input value={apps} onChange={(e) => set(e.target.value)} placeholder="填写完整应用名" />
        </label>
        <button
          disabled={locked}
          onClick={() => {
            if (confirm('新排除应用的旧历史会保留，相关分析和追问将被移除。'))
              void change({ excluded: split(apps) })
          }}
        >
          保存应用范围
        </button>
      </article>
      <article className="vs-item">
        <h3>成长与回顾</h3>
        <label className="vs-check">
          <input
            type="checkbox"
            checked={p.enabled}
            onChange={(e) => change({ enabled: e.target.checked })}
          />
          开启个人成长
        </label>
        <p>只在本机整理你选中的内容。关闭后暂停成长分析和追问，已保存的进展不会自动删除。</p>
        {p.enabled && (
          <>
            <label className="vs-check">
              <input
                type="checkbox"
                checked={p.future}
                onChange={(e) => change({ future: e.target.checked })}
              />
              新记录自动加入成长
            </label>
            <label className="vs-check">
              <input
                type="checkbox"
                checked={p.paused}
                onChange={(e) => change({ paused: e.target.checked })}
              />
              暂停首页追问
            </label>
            <small>已加入 {data.total} 条。按日期加入旧记录会跳过明确排除的内容。</small>
            <div className="vs-actions">
              <input type="date" value={from} onChange={(e) => start(e.target.value)} /> 至{' '}
              <input type="date" value={to} onChange={(e) => end(e.target.value)} />
              <button
                disabled={locked}
                onClick={() => save({ op: 'range', from, to }, '已加入所选日期的记录')}
              >
                加入成长
              </button>
            </div>
          </>
        )}
      </article>
      <article className="vs-item">
        <h3>备份与恢复</h3>
        <p>最近一次本机备份&emsp;{fmt(data.last)}</p>
        {data.failed && <p role="alert">{data.failed}</p>}
        <p>
          本机自动备份依赖当前 Windows 使用者，最多保留 7
          个有变更的日期。换电脑前请另存带密码的备份。历史文字和后续可迁移，不包含登录信息、服务密钥或录音。
        </p>
        <div className="vs-actions">
          <input
            type="password"
            autoComplete="off"
            placeholder="备份密码（至少 10 个字符）"
            value={pass}
            onChange={(e) => {
              password(e.target.value)
              show(undefined)
            }}
          />
          <input
            type="password"
            autoComplete="off"
            placeholder="新建备份时再输入一次"
            value={check}
            onChange={(e) => repeat(e.target.value)}
          />
        </div>
        <small>请自行保管密码，遗忘后无法找回。恢复外部备份只需填写第一栏。</small>
        <div className="vs-actions">
          <button disabled={locked} className="primary" onClick={() => file('backup')}>
            另存加密备份
          </button>
          <button disabled={locked} onClick={() => file('preview')}>
            选择备份预览
          </button>
          <button disabled={locked} onClick={() => file('export')}>
            完整文字导出
          </button>
        </div>
        <details className="vs-versions">
          <summary>本机恢复点（{names.length}）</summary>
          {names.map((n) => (
            <button disabled={locked} key={n} onClick={() => file('auto', { name: n })}>
              {n.slice(5, 9)}-{n.slice(9, 11)}-{n.slice(11, 13)}&emsp;{n.slice(14, 16)}:
              {n.slice(16, 18)}&emsp;预览
            </button>
          ))}
        </details>
        {notice && <p role="status">{notice}</p>}
        {preview && (
          <div className="vs-message">
            备份于 {fmt(preview.date)} · {preview.count} 条<br />
            {fmt(preview.first)} 至 {fmt(preview.latest)}
            <p>恢复时跳过本机已删除及已有记录。旧副本和外部导出可能包含后来删除的信息。</p>
            <button disabled={locked} onClick={() => file('restore', { token: preview.token })}>
              确认补入
            </button>{' '}
            <button onClick={() => show(undefined)}>取消</button>
          </div>
        )}
      </article>
      <article className="vs-item">
        <h3>文字保留时间</h3>
        <p>到期后会清除旧记录及相应的回顾。旧版数据库与自行导出的副本需单独保管。</p>
        <select
          aria-label="保留时间"
          value={p.keep}
          onChange={(e) => {
            const keep = Number(e.target.value)
            if (
              !keep ||
              confirm(
                '将自动删除超过 ' + keep + ' 天的记录及后续，无法用本机旧备份撤销。确认继续？',
              )
            )
              void change({ keep })
          }}
        >
          <option value="0">保留至我主动删除</option>
          {[30, 90, 365].map((n) => (
            <option key={n} value={n}>
              保留 {n} 天
            </option>
          ))}
        </select>
      </article>
    </>
  )
}

export function SourceTools({
  entry,
  refresh,
}: {
  entry: {
    id: number
    created_at: string
    raw_text: string
    app_name: string
    polished_text: string
    corrected_text: string | null
  }
  refresh: () => Promise<void>
}) {
  const row = {
    id: entry.id,
    at: entry.created_at,
    raw: entry.raw_text,
    polished: entry.polished_text,
    corrected: entry.corrected_text || undefined,
    app: entry.app_name,
    note: {} as Note,
  }
  const change = async (op: string) => {
    if (
      op !== 'include' &&
      !confirm(
        op === 'remove'
          ? '删除这条记录和相关进展？本机旧备份也不会恢复此条。'
          : '保留历史文字，移除关联追问和进展，并从后续分析中排除？',
      )
    )
      return
    try {
      if (op === 'include' && !(await call<Board>({ op: 'info' })).prefs.enabled) {
        if (!confirm('开启个人成长并仅加入这条记录？成长分析在本机进行，不会自动加入其他历史。'))
          return
        await call({ op: 'settings', enabled: true, future: false })
      }
      await call({ op, id: row.id })
      await refresh()
      window.dispatchEvent(new Event('vs-growth-change'))
      toast.success(op === 'remove' ? '已删除' : op === 'include' ? '已加入成长' : '已排除')
    } catch (e) {
      err(e)
    }
  }
  return (
    <div className="vs-growth vs-source">
      {versions(row)}
      <div className="vs-actions">
        <button
          onClick={() => document.dispatchEvent(new CustomEvent('vs-growth-open', { detail: row }))}
        >
          以后问我
        </button>
        <button onClick={() => change('include')}>加入成长</button>
        <button onClick={() => change('exclude')}>不参与分析</button>
        <button onClick={() => change('remove')}>删除</button>
      </div>
    </div>
  )
}
