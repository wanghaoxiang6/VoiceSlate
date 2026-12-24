import { Growth, SourceTools } from '../Growth'
import type { ReactNode } from 'react'
import { useEffect, useMemo, useState } from 'react'
import { AnimatePresence, motion } from 'framer-motion'
import { Search, Copy, Trash2, PencilLine, RotateCcw, Check, X } from 'lucide-react'
import { spring } from '../../lib/animations'
import type {
  CorpusInsights,
  MemoryCenter,
  MemoryEntryCard,
  MemoryType,
} from '../../stores/appStore'
import { useAppStore } from '../../stores/appStore'
import {
  addMemoryEntry,
  clearHistory,
  getCorpusInsights,
  getMemoryCenter,
  getHistory,
  getHistoryStats,
  searchCorpusArchives,
  searchHistory,
  deleteMemoryEntry,
  setMemoryEntryEnabled,
  updateHistoryCorrection,
} from '../../lib/tauri'
import { toast } from '../Toast'
import { getHistoryDisplayText } from '../../lib/history'
import {
  clusterKeywordLine,
  formatCorpusInsightsMarkdown,
  formatDateTime,
  formatLanguageLabel,
} from '../../lib/corpus'
import { MemoryPanel } from './MemoryPanel'

export function History() {
  const history = useAppStore((s) => s.history)
  const setHistory = useAppStore((s) => s.setHistory)
  const setHistoryStats = useAppStore((s) => s.setHistoryStats)
  const uiLanguage = useAppStore((s) => s.config.ui_language)
  const isZh = uiLanguage === 'zh'
  const [search, setSearch] = useState('')
  const [copiedId, setCopiedId] = useState<number | null>(null)
  const [editingId, setEditingId] = useState<number | null>(null)
  const [draftText, setDraftText] = useState('')
  const [savingId, setSavingId] = useState<number | null>(null)
  const [insights, setInsights] = useState<CorpusInsights | null>(null)
  const [loadingInsights, setLoadingInsights] = useState(false)
  const [insightsError, setInsightsError] = useState<string | null>(null)
  const [copyingDigest, setCopyingDigest] = useState(false)
  const [panelTab, setPanelTab] = useState<'records' | 'archives' | 'insights' | 'memory'>(
    'records',
  )
  const [searchResults, setSearchResults] = useState<typeof history>([])
  const [searchingRecords, setSearchingRecords] = useState(false)
  const [searchingArchives, setSearchingArchives] = useState(false)
  const [rangePreset, setRangePreset] = useState<'all' | '7d' | '30d' | 'custom'>('all')
  const [customStartDate, setCustomStartDate] = useState('')
  const [customEndDate, setCustomEndDate] = useState('')
  const [archiveSearchResults, setArchiveSearchResults] = useState<{
    daily: CorpusInsights['recent_daily_archives']
    weekly: CorpusInsights['recent_weekly_archives']
  } | null>(null)
  const [memoryCenter, setMemoryCenter] = useState<MemoryCenter | null>(null)
  const [loadingMemory, setLoadingMemory] = useState(false)
  const [memoryError, setMemoryError] = useState<string | null>(null)
  const [memoryDraftSummary, setMemoryDraftSummary] = useState('')
  const [memoryDraftType, setMemoryDraftType] = useState<MemoryType>('personal')
  const [savingMemory, setSavingMemory] = useState(false)

  const activeRange = useMemo(() => {
    if (rangePreset === 'all') {
      return { startDate: null as string | null, endDate: null as string | null }
    }

    if (rangePreset === 'custom') {
      return {
        startDate: customStartDate || null,
        endDate: customEndDate || null,
      }
    }

    const today = new Date()
    const offset = rangePreset === '7d' ? 6 : 29
    const start = new Date(today)
    start.setDate(today.getDate() - offset)
    return {
      startDate: toDateInputValue(start),
      endDate: toDateInputValue(today),
    }
  }, [customEndDate, customStartDate, rangePreset])

  useEffect(() => {
    void refreshHistory(false)
  }, [history.length, activeRange.endDate, activeRange.startDate, panelTab])

  useEffect(() => {
    const trimmed = search.trim()
    if (!trimmed) {
      setSearchResults([])
      setSearchingRecords(false)
      return
    }

    let cancelled = false
    setSearchingRecords(true)
    const timer = window.setTimeout(() => {
      void searchHistory(trimmed, 200, activeRange.startDate, activeRange.endDate)
        .then((results) => {
          if (!cancelled) {
            setSearchResults(results)
          }
        })
        .catch((error) => {
          console.error('Failed to search history:', error)
          if (!cancelled) {
            setSearchResults([])
            toast.error(isZh ? '历史搜索失败' : 'History search failed')
          }
        })
        .finally(() => {
          if (!cancelled) {
            setSearchingRecords(false)
          }
        })
    }, 180)

    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [search, isZh, activeRange.endDate, activeRange.startDate])

  useEffect(() => {
    const trimmed = search.trim()
    if (!trimmed || panelTab !== 'archives') {
      setArchiveSearchResults(null)
      setSearchingArchives(false)
      return
    }

    let cancelled = false
    setSearchingArchives(true)
    const timer = window.setTimeout(() => {
      void searchCorpusArchives(trimmed, activeRange.startDate, activeRange.endDate, 12)
        .then((results) => {
          if (!cancelled) {
            setArchiveSearchResults(results)
          }
        })
        .catch((error) => {
          console.error('Failed to search archives:', error)
          if (!cancelled) {
            setArchiveSearchResults(null)
            toast.error(isZh ? '归档搜索失败' : 'Archive search failed')
          }
        })
        .finally(() => {
          if (!cancelled) {
            setSearchingArchives(false)
          }
        })
    }, 180)

    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [search, isZh, activeRange.endDate, activeRange.startDate, panelTab])

  const filtered = useMemo(
    () => (search.trim() ? searchResults : history),
    [history, search, searchResults],
  )

  const filteredDailyArchives = useMemo(() => {
    if (!insights) return []
    if (search.trim()) {
      return archiveSearchResults?.daily ?? []
    }
    return insights.recent_daily_archives
  }, [archiveSearchResults, insights, search])

  const filteredWeeklyArchives = useMemo(() => {
    if (!insights) return []
    if (search.trim()) {
      return archiveSearchResults?.weekly ?? []
    }
    return insights.recent_weekly_archives
  }, [archiveSearchResults, insights, search])

  const grouped = useMemo(() => {
    const map = new Map<string, typeof filtered>()
    for (const entry of filtered) {
      const date = entry.created_at.split('T')[0] || entry.created_at.split(' ')[0]
      const today = new Date().toISOString().split('T')[0]
      const yesterday = new Date(Date.now() - 86400000).toISOString().split('T')[0]
      const label =
        date === today
          ? isZh
            ? '今天'
            : 'Today'
          : date === yesterday
            ? isZh
              ? '昨天'
              : 'Yesterday'
            : date
      if (!map.has(label)) map.set(label, [])
      map.get(label)!.push(entry)
    }
    return map
  }, [filtered, isZh])

  async function loadInsights(rebuild: boolean) {
    if (history.length === 0 && !rebuild) {
      setInsights(null)
      setInsightsError(null)
      return
    }

    try {
      setLoadingInsights(true)
      setInsightsError(null)
      const nextInsights = await getCorpusInsights(
        rebuild,
        activeRange.startDate,
        activeRange.endDate,
      )
      setInsights(nextInsights)
    } catch (error) {
      console.error('Failed to load corpus insights:', error)
      setInsightsError(isZh ? '语料分析加载失败' : 'Failed to load corpus insights')
    } finally {
      setLoadingInsights(false)
    }
  }

  async function loadMemoryCenter(rebuild: boolean) {
    try {
      setLoadingMemory(true)
      setMemoryError(null)
      const nextCenter = await getMemoryCenter(rebuild)
      setMemoryCenter(nextCenter)
    } catch (error) {
      console.error('Failed to load memory center:', error)
      setMemoryError(isZh ? '记忆中心加载失败' : 'Failed to load memory center')
    } finally {
      setLoadingMemory(false)
    }
  }

  const handleCopy = (id: number, text: string) => {
    navigator.clipboard
      .writeText(text)
      .then(() => {
        setCopiedId(id)
        setTimeout(() => setCopiedId(null), 1500)
      })
      .catch(() => {
        toast.error(isZh ? '复制失败' : 'Failed to copy')
      })
  }

  const handleCopyLooseText = async (text: string, successMessage: string) => {
    try {
      await navigator.clipboard.writeText(text)
      toast.success(successMessage)
    } catch (error) {
      console.error('Failed to copy free-form text:', error)
      toast.error(isZh ? '复制失败' : 'Failed to copy')
    }
  }

  const refreshHistory = async (rebuildInsights = false, rebuildMemory = false) => {
    const [nextHistory, stats, nextInsights, nextMemoryCenter] = await Promise.all([
      getHistory(200, 0, activeRange.startDate, activeRange.endDate),
      getHistoryStats(),
      panelTab === 'records' || panelTab === 'memory'
        ? null
        : getCorpusInsights(rebuildInsights, activeRange.startDate, activeRange.endDate),
      panelTab === 'memory' ? getMemoryCenter(rebuildMemory) : null,
    ])
    setHistory(nextHistory)
    setHistoryStats(stats)
    setInsights(nextInsights)
    setInsightsError(null)
    setMemoryCenter(nextMemoryCenter)
    setMemoryError(null)

    const trimmed = search.trim()
    if (trimmed) {
      const [nextSearchResults, nextArchiveSearchResults] = await Promise.all([
        searchHistory(trimmed, 200, activeRange.startDate, activeRange.endDate),
        panelTab === 'archives'
          ? searchCorpusArchives(trimmed, activeRange.startDate, activeRange.endDate, 12)
          : null,
      ])
      setSearchResults(nextSearchResults)
      setArchiveSearchResults(nextArchiveSearchResults)
    }
  }

  const handleClear = async () => {
    const confirmed = window.confirm(
      isZh
        ? '清空当前使用者全部历史、进展和记忆？本机旧备份也不会恢复这些记录。'
        : 'Clear all history? This cannot be undone.',
    )
    if (!confirmed) return

    try {
      await clearHistory()
      window.dispatchEvent(new Event('vs-growth-change'))
      setHistory([])
      setInsights(null)
      setMemoryCenter(null)
      setInsightsError(null)
      setMemoryError(null)
      setHistoryStats({
        total_entries: 0,
        total_duration_ms: 0,
        total_characters: 0,
        estimated_saved_ms: 0,
        average_chars_per_minute: 0,
        month_entries: 0,
        month_duration_ms: 0,
        month_characters: 0,
        month_llm_input_tokens: 0,
        month_llm_output_tokens: 0,
        month_stt_cost_cny: 0,
        month_llm_cost_usd: 0,
        total_llm_input_tokens: 0,
        total_llm_output_tokens: 0,
        total_stt_cost_cny: 0,
        total_llm_cost_usd: 0,
      })
    } catch (error) {
      console.error('Failed to clear history:', error)
      toast.error(isZh ? '清空历史失败' : 'Failed to clear history')
    }
  }

  const handleStartEdit = (id: number, text: string) => {
    setEditingId(id)
    setDraftText(text)
  }

  const handleCancelEdit = () => {
    setEditingId(null)
    setDraftText('')
  }

  const handleSaveEdit = async (entryId: number, polishedText: string) => {
    const trimmed = draftText.trim()
    const payload = !trimmed || trimmed === polishedText.trim() ? null : trimmed

    try {
      setSavingId(entryId)
      await updateHistoryCorrection(entryId, payload)
      await refreshHistory(true)
      setEditingId(null)
      setDraftText('')
      toast.success(isZh ? '纠错已保存' : 'Correction saved')
    } catch (error) {
      console.error('Failed to update correction:', error)
      toast.error(isZh ? '保存纠错失败' : 'Failed to save correction')
    } finally {
      setSavingId(null)
    }
  }

  const handleResetCorrection = async (entryId: number) => {
    try {
      setSavingId(entryId)
      await updateHistoryCorrection(entryId, null)
      await refreshHistory(true)
      toast.success(isZh ? '已恢复原始输出' : 'Original output restored')
    } catch (error) {
      console.error('Failed to reset correction:', error)
      toast.error(isZh ? '恢复失败' : 'Failed to restore original output')
    } finally {
      setSavingId(null)
    }
  }

  const handleCopyDigest = async () => {
    if (!insights) return
    try {
      setCopyingDigest(true)
      await navigator.clipboard.writeText(formatCorpusInsightsMarkdown(insights, isZh))
      toast.success(isZh ? '语料汇总已复制' : 'Corpus digest copied')
    } catch (error) {
      console.error('Failed to copy corpus digest:', error)
      toast.error(isZh ? '复制汇总失败' : 'Failed to copy digest')
    } finally {
      setCopyingDigest(false)
    }
  }

  const handleRebuildMemory = async () => {
    await loadMemoryCenter(true)
  }

  const handleAddMemory = async () => {
    const summary = memoryDraftSummary.trim()
    if (!summary || savingMemory) return

    try {
      setSavingMemory(true)
      await addMemoryEntry({
        memory_type: memoryDraftType,
        source: 'manual',
        summary,
        tags: [],
        confidence: 1,
      })
      setMemoryDraftSummary('')
      await loadMemoryCenter(false)
      toast.success(isZh ? '记忆已保存' : 'Memory saved')
    } catch (error) {
      console.error('Failed to add manual memory:', error)
      toast.error(isZh ? '保存记忆失败' : 'Failed to save memory')
    } finally {
      setSavingMemory(false)
    }
  }

  const handleToggleMemory = async (card: MemoryEntryCard) => {
    try {
      await setMemoryEntryEnabled(card.id, !card.enabled)
      await loadMemoryCenter(false)
      toast.success(
        card.enabled
          ? isZh
            ? '记忆已停用'
            : 'Memory disabled'
          : isZh
            ? '记忆已启用'
            : 'Memory enabled',
      )
    } catch (error) {
      console.error('Failed to toggle memory entry:', error)
      toast.error(isZh ? '更新记忆状态失败' : 'Failed to update memory')
    }
  }

  const handleDeleteMemory = async (card: MemoryEntryCard) => {
    const confirmed = window.confirm(isZh ? '确定要删除这条记忆吗？' : 'Delete this memory entry?')
    if (!confirmed) return

    try {
      await deleteMemoryEntry(card.id)
      await loadMemoryCenter(false)
      toast.success(isZh ? '记忆已删除' : 'Memory deleted')
    } catch (error) {
      console.error('Failed to delete memory entry:', error)
      toast.error(isZh ? '删除记忆失败' : 'Failed to delete memory')
    }
  }

  return (
    <div className="w-full h-full bg-bg-primary text-text-primary flex flex-col">
      <div className="flex items-center justify-between px-5 pt-4 pb-3 border-b border-border">
        <h2 className="app-page-title">{isZh ? '历史记录' : 'History'}</h2>
        <Growth refresh={() => refreshHistory(true)} />
      </div>

      <div className="px-5 py-3 space-y-3">
        <div className="relative">
          <Search
            size={14}
            className="absolute left-3 top-1/2 -translate-y-1/2 text-text-tertiary"
          />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={isZh ? '搜索历史记录...' : 'Search history...'}
            className="ui-input-focus w-full pl-8 pr-3 py-2.5 bg-bg-secondary border border-border rounded-[14px] text-[13px] text-text-primary outline-none transition-all jelly-btn"
            style={{ transform: 'none' }}
          />
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <RangePresetButton
            active={rangePreset === 'all'}
            label={isZh ? '全部' : 'All'}
            onClick={() => setRangePreset('all')}
          />
          <RangePresetButton
            active={rangePreset === '7d'}
            label={isZh ? '最近 7 天' : 'Last 7 days'}
            onClick={() => setRangePreset('7d')}
          />
          <RangePresetButton
            active={rangePreset === '30d'}
            label={isZh ? '最近 30 天' : 'Last 30 days'}
            onClick={() => setRangePreset('30d')}
          />
          <RangePresetButton
            active={rangePreset === 'custom'}
            label={isZh ? '自定义' : 'Custom'}
            onClick={() => setRangePreset('custom')}
          />
        </div>

        {rangePreset === 'custom' && (
          <div className="grid gap-2 md:grid-cols-2">
            <label className="space-y-1">
              <span className="text-[11px] text-text-tertiary">
                {isZh ? '开始日期' : 'Start date'}
              </span>
              <input
                type="date"
                value={customStartDate}
                onChange={(e) => setCustomStartDate(e.target.value)}
                className="ui-input-focus w-full rounded-[12px] border border-border bg-bg-secondary px-3 py-2 text-[12px] text-text-primary outline-none"
              />
            </label>
            <label className="space-y-1">
              <span className="text-[11px] text-text-tertiary">
                {isZh ? '结束日期' : 'End date'}
              </span>
              <input
                type="date"
                value={customEndDate}
                onChange={(e) => setCustomEndDate(e.target.value)}
                className="ui-input-focus w-full rounded-[12px] border border-border bg-bg-secondary px-3 py-2 text-[12px] text-text-primary outline-none"
              />
            </label>
          </div>
        )}

        {history.length > 0 && (
          <div className="jelly-card ui-bubble-card rounded-[18px] border border-border bg-bg-secondary/50 px-4 py-4 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="space-y-1">
                <p className="app-card-title">
                  {isZh
                    ? '原始记录、周期归档与语料分析'
                    : 'Raw records, archives, and corpus insights'}
                </p>
                <p className="app-meta-label normal-case tracking-[0.04em]">
                  {insights?.last_updated_at
                    ? `${isZh ? '最近更新' : 'Last updated'}: ${formatDateTime(insights.last_updated_at)}`
                    : isZh
                      ? '基于历史记录在本地持续分析，不上传额外语料。'
                      : 'Analyzes your local history without uploading extra corpus data.'}
                </p>
                {search.trim() && (
                  <p className="text-[11px] text-text-tertiary">
                    {panelTab === 'archives'
                      ? searchingArchives
                        ? isZh
                          ? '正在通过本地全文索引搜索归档...'
                          : 'Searching archives with the local full-text index...'
                        : isZh
                          ? '归档搜索已切换为本地全文检索。'
                          : 'Archive search is using the local full-text index.'
                      : searchingRecords
                        ? isZh
                          ? '正在通过本地全文索引搜索原始记录...'
                          : 'Searching raw records with the local full-text index...'
                        : isZh
                          ? '原始记录搜索已切换为本地全文检索。'
                          : 'Raw record search is using the local full-text index.'}
                  </p>
                )}
              </div>

              <div className="flex flex-wrap gap-2">
                <button
                  onClick={() => void loadInsights(true)}
                  disabled={loadingInsights}
                  className="app-button-secondary rounded-[10px] px-3 py-2 text-[12px]"
                >
                  {loadingInsights
                    ? isZh
                      ? '分析中...'
                      : 'Analyzing...'
                    : isZh
                      ? '重新分析'
                      : 'Rebuild insights'}
                </button>
                <button
                  onClick={() => void handleCopyDigest()}
                  disabled={!insights || copyingDigest}
                  className="app-button-primary rounded-[10px] px-3 py-2 text-[12px]"
                >
                  {copyingDigest
                    ? isZh
                      ? '复制中...'
                      : 'Copying...'
                    : isZh
                      ? '复制汇总'
                      : 'Copy digest'}
                </button>
              </div>
            </div>

            <div className="flex flex-wrap gap-2">
              <PanelTabButton
                active={panelTab === 'records'}
                label={isZh ? '原始记录' : 'Raw records'}
                onClick={() => setPanelTab('records')}
              />
              <PanelTabButton
                active={panelTab === 'archives'}
                label={isZh ? '周期归档' : 'Archives'}
                onClick={() => setPanelTab('archives')}
              />
              <PanelTabButton
                active={panelTab === 'insights'}
                label={isZh ? '语料分析' : 'Insights'}
                onClick={() => setPanelTab('insights')}
              />
              <PanelTabButton
                active={panelTab === 'memory'}
                label={isZh ? '记忆中心' : 'Memory'}
                onClick={() => setPanelTab('memory')}
              />
            </div>

            {panelTab === 'memory' ? (
              <MemoryPanel
                isZh={isZh}
                memoryCenter={memoryCenter}
                loading={loadingMemory}
                error={memoryError}
                draftSummary={memoryDraftSummary}
                draftType={memoryDraftType}
                saving={savingMemory}
                onDraftSummaryChange={setMemoryDraftSummary}
                onDraftTypeChange={setMemoryDraftType}
                onToggleMemory={handleToggleMemory}
                onDeleteMemory={handleDeleteMemory}
                onAddMemory={() => void handleAddMemory()}
                onRebuild={() => void handleRebuildMemory()}
              />
            ) : insightsError ? (
              <div className="rounded-[14px] border border-error/30 bg-error/5 px-3 py-3 text-[12px] text-error">
                {insightsError}
              </div>
            ) : insights ? (
              <div className="space-y-4">
                {panelTab === 'records' && (
                  <InsightCard title={isZh ? '已保存的历史记录' : 'Saved records'}>
                    <div className="space-y-2 text-[12px] text-text-secondary">
                      <p>
                        {isZh
                          ? `本页显示 ${history.length} 条最近记录。可逐条查看首次识别、整理稿与个人修订。`
                          : `${history.length} recent entries are preserved. The timeline below remains the verbatim record.`}
                      </p>
                      <p>
                        {isZh
                          ? '如果你后面要让 AI 学习，最稳的是用“周期归档”里的按天/按周原文，再配合下方逐条时间线。'
                          : 'For future AI learning, use the day/week verbatim archives together with the raw timeline below.'}
                      </p>
                    </div>
                  </InsightCard>
                )}

                {panelTab === 'archives' && (
                  <div className="space-y-4">
                    <InsightCard title={isZh ? '词汇使用变化' : 'Vocabulary progress'}>
                      <div className="grid gap-3 md:grid-cols-3">
                        {insights.vocabulary_progress.length === 0 ? (
                          <p className="text-[12px] text-text-tertiary">
                            {isZh
                              ? '继续录入后这里会出现词汇使用变化趋势。'
                              : 'Vocabulary trends will appear after more usage.'}
                          </p>
                        ) : (
                          insights.vocabulary_progress.slice(0, 6).map((point) => (
                            <div
                              key={point.label}
                              className="jelly-card ui-bubble-card-subtle rounded-[12px] border border-border bg-bg-primary/80 px-3 py-3 space-y-1"
                            >
                              <p className="app-card-title">{point.label}</p>
                              <p className="text-[11px] text-text-secondary">
                                {isZh ? '词项' : 'Tokens'} {point.total_tokens} ·{' '}
                                {isZh ? '去重' : 'Unique'} {point.unique_terms}
                              </p>
                              <p className="text-[11px] text-text-secondary">
                                {isZh ? '多样性' : 'Diversity'} {point.lexical_diversity} ·{' '}
                                {isZh ? '均长' : 'Avg chars'} {point.average_entry_characters}
                              </p>
                            </div>
                          ))
                        )}
                      </div>
                    </InsightCard>

                    <InsightCard title={isZh ? '按天归档 · 首次识别' : 'Daily verbatim archives'}>
                      <ArchiveList
                        archives={filteredDailyArchives}
                        isZh={isZh}
                        onCopy={(text) =>
                          void handleCopyLooseText(
                            text,
                            isZh ? '按天归档已复制' : 'Daily archive copied',
                          )
                        }
                      />
                    </InsightCard>

                    <InsightCard title={isZh ? '按周归档 · 首次识别' : 'Weekly verbatim archives'}>
                      <ArchiveList
                        archives={filteredWeeklyArchives}
                        isZh={isZh}
                        onCopy={(text) =>
                          void handleCopyLooseText(
                            text,
                            isZh ? '按周归档已复制' : 'Weekly archive copied',
                          )
                        }
                      />
                    </InsightCard>
                  </div>
                )}

                {panelTab === 'insights' && (
                  <>
                    <div className="grid gap-3 md:grid-cols-2">
                      <InsightCard title={isZh ? '高频词 · 涉及条数' : 'Frequent terms'}>
                        <TagList
                          emptyLabel={isZh ? '还没有足够语料' : 'Not enough corpus yet'}
                          items={insights.profile.frequent_terms}
                          renderItem={(term) => `${term.term} · ${term.count}`}
                        />
                      </InsightCard>

                      <InsightCard title={isZh ? '思维倾向' : 'Thought patterns'}>
                        <TagList
                          emptyLabel={isZh ? '还没有明显模式' : 'No clear pattern yet'}
                          items={insights.profile.thought_patterns}
                          renderItem={(item) => `${item.label} · ${item.score}`}
                        />
                      </InsightCard>

                      <InsightCard title={isZh ? '语义偏好' : 'Semantic preferences'}>
                        <TagList
                          emptyLabel={
                            isZh
                              ? '继续使用后会逐步形成画像'
                              : 'Profile will improve with more usage'
                          }
                          items={insights.profile.semantic_preferences}
                          renderItem={(item) => `${item.label} · ${item.score}`}
                        />
                      </InsightCard>

                      <InsightCard title={isZh ? '语言分布' : 'Language breakdown'}>
                        <TagList
                          emptyLabel={isZh ? '暂无数据' : 'No data yet'}
                          items={insights.profile.language_breakdown}
                          renderItem={(item) =>
                            `${formatLanguageLabel(item.language, isZh)} · ${item.count}`
                          }
                        />
                      </InsightCard>
                    </div>

                    <InsightCard title={isZh ? '常谈话题' : 'Topic clusters'}>
                      <div className="space-y-3">
                        {insights.profile.topic_clusters.length === 0 ? (
                          <p className="text-[12px] text-text-tertiary">
                            {isZh
                              ? '再多用几次后，这里会出现更稳定的话题聚类。'
                              : 'Use it a bit more to reveal stable clusters.'}
                          </p>
                        ) : (
                          insights.profile.topic_clusters.map((cluster) => (
                            <div
                              key={`${cluster.label}-${cluster.score}`}
                              className="jelly-card ui-bubble-card-subtle rounded-[12px] border border-border bg-bg-primary/80 px-3 py-3"
                            >
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <p className="text-[12px] font-medium text-text-primary">
                                  {cluster.label}
                                </p>
                                <span className="text-[11px] text-text-tertiary">
                                  {isZh ? '热度' : 'Score'} {cluster.score}
                                </span>
                              </div>
                              <p className="mt-1 text-[11px] text-text-secondary">
                                {clusterKeywordLine(cluster)}
                              </p>
                              {cluster.sample_texts[0] && (
                                <p className="mt-2 text-[12px] text-text-tertiary whitespace-pre-wrap">
                                  {cluster.sample_texts[0]}
                                </p>
                              )}
                            </div>
                          ))
                        )}
                      </div>
                    </InsightCard>

                    <InsightCard title={isZh ? '最近每日汇总' : 'Recent daily digests'}>
                      <div className="space-y-3">
                        {insights.recent_daily_summaries.length === 0 ? (
                          <p className="text-[12px] text-text-tertiary">
                            {isZh ? '还没有可汇总的语料。' : 'No digestable corpus yet.'}
                          </p>
                        ) : (
                          insights.recent_daily_summaries.map((summary) => (
                            <div
                              key={summary.date}
                              className="jelly-card ui-bubble-card-subtle rounded-[14px] border border-border bg-bg-primary/80 px-3 py-3 space-y-3"
                            >
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <div>
                                  <p className="text-[12px] font-medium text-text-primary">
                                    {summary.date}
                                  </p>
                                  <p className="text-[11px] text-text-tertiary">
                                    {isZh ? '口述条数' : 'Entries'} {summary.entry_count}
                                  </p>
                                </div>
                                <TagList
                                  compact
                                  emptyLabel=""
                                  items={summary.language_breakdown}
                                  renderItem={(item) =>
                                    `${formatLanguageLabel(item.language, isZh)} · ${item.count}`
                                  }
                                />
                              </div>

                              <div className="space-y-2">
                                <DigestLine
                                  label={isZh ? '关键词' : 'Keywords'}
                                  value={summary.top_terms.map((term) => term.term).join(' / ')}
                                />
                                <DigestLine
                                  label={isZh ? '要点' : 'Key points'}
                                  value={summary.key_points.join(' / ')}
                                />
                                <DigestLine
                                  label={isZh ? '待办' : 'Todos'}
                                  value={summary.todo_items.join(' / ')}
                                />
                                <DigestLine
                                  label={isZh ? '灵感' : 'Inspiration'}
                                  value={summary.inspiration_cards.join(' / ')}
                                />
                              </div>

                              {summary.top_topics.length > 0 && (
                                <div className="flex flex-wrap gap-2">
                                  {summary.top_topics.map((topic) => (
                                    <span
                                      key={`${summary.date}-${topic.label}`}
                                      className="rounded-full bg-accent/10 px-2.5 py-1 text-[11px] text-accent"
                                    >
                                      {topic.label}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </div>
                          ))
                        )}
                      </div>
                    </InsightCard>
                  </>
                )}
              </div>
            ) : (
              <div className="rounded-[14px] border border-border bg-bg-primary/70 px-3 py-3 text-[12px] text-text-tertiary">
                {loadingInsights
                  ? isZh
                    ? '正在分析历史语料...'
                    : 'Analyzing your history...'
                  : isZh
                    ? '下面是最近保存的记录。打开“我的成长”可以按主题回顾，或选一条记录让它以后再问你。'
                    : 'Frequent terms, daily summaries, todos, and inspirations will appear here.'}
              </div>
            )}
          </div>
        )}
      </div>

      <div className="flex-1 overflow-y-auto px-5 pb-4">
        {filtered.length === 0 ? (
          <p className="text-center text-text-tertiary text-[13px] py-12">
            {search ? (
              isZh ? (
                '没有匹配结果'
              ) : (
                'No matching results'
              )
            ) : (
              <>
                {isZh ? '暂无历史记录。' : 'No history yet.'}
                <br />
                <span className="text-[12px]">
                  {isZh
                    ? '按下快捷键开始录音，转录内容会显示在这里。'
                    : 'Press your hotkey to start recording.'}
                </span>
              </>
            )}
          </p>
        ) : (
          <AnimatePresence>
            {Array.from(grouped.entries()).map(([label, entries]) => (
              <div key={label} className="mb-4">
                <h3 className="text-[11px] font-medium text-text-tertiary uppercase tracking-wider mb-2 px-1 pb-1 border-b border-border">
                  {label}
                </h3>
                <div className="space-y-2">
                  {entries.map((entry) => {
                    const displayText = getHistoryDisplayText(entry)
                    const isEditing = editingId === entry.id
                    const hasCorrection = !!entry.corrected_text?.trim()

                    return (
                      <motion.div
                        key={entry.id}
                        className="group jelly-card ui-bubble-card-subtle rounded-[12px] border border-border bg-bg-secondary/50 px-3 py-3"
                      >
                        <div className="flex items-start gap-3">
                          <div className="flex-1 min-w-0 space-y-2">
                            <div className="flex items-center gap-2 flex-wrap">
                              <p className="text-[11px] text-text-tertiary">
                                {(entry.created_at.split('T')[1] || '').slice(0, 5)} ·{' '}
                                {entry.app_name}
                              </p>
                              {hasCorrection && (
                                <span className="inline-flex rounded-full bg-accent/10 px-2 py-0.5 text-[10px] text-accent">
                                  {isZh ? '已纠错' : 'Corrected'}
                                </span>
                              )}
                            </div>

                            {isEditing ? (
                              <>
                                <textarea
                                  value={draftText}
                                  onChange={(e) => setDraftText(e.target.value)}
                                  className="ui-input-focus w-full min-h-[110px] rounded-[12px] border border-border bg-bg-primary px-3 py-2.5 text-[13px] leading-relaxed text-text-primary outline-none"
                                />
                                <div className="rounded-[10px] bg-bg-primary px-3 py-2 text-[12px] text-text-secondary space-y-1">
                                  <p className="font-medium text-text-primary">
                                    {isZh ? '识别参考' : 'Recognition reference'}
                                  </p>
                                  <p>{entry.raw_text}</p>
                                </div>
                              </>
                            ) : (
                              <>
                                <p className="whitespace-pre-wrap text-[13px] text-text-primary leading-relaxed">
                                  {displayText}
                                </p>
                                {hasCorrection && (
                                  <p className="text-[11px] text-text-tertiary whitespace-pre-wrap">
                                    {isZh ? '原始输出：' : 'Original output: '}
                                    {entry.polished_text}
                                  </p>
                                )}
                              </>
                            )}
                            {!isEditing && (
                              <SourceTools entry={entry} refresh={() => refreshHistory(true)} />
                            )}
                          </div>

                          <div className="flex flex-col items-end gap-1.5 flex-shrink-0">
                            {isEditing ? (
                              <>
                                <IconButton
                                  icon={Check}
                                  label={isZh ? '保存' : 'Save'}
                                  onClick={() => handleSaveEdit(entry.id, entry.polished_text)}
                                  disabled={savingId === entry.id}
                                />
                                <IconButton
                                  icon={X}
                                  label={isZh ? '取消' : 'Cancel'}
                                  onClick={handleCancelEdit}
                                  disabled={savingId === entry.id}
                                />
                              </>
                            ) : (
                              <>
                                <IconButton
                                  icon={Copy}
                                  label={isZh ? '复制' : 'Copy'}
                                  onClick={() => handleCopy(entry.id, displayText)}
                                />
                                <IconButton
                                  icon={PencilLine}
                                  label={isZh ? '纠错' : 'Correct'}
                                  onClick={() => handleStartEdit(entry.id, displayText)}
                                />
                                {hasCorrection && (
                                  <IconButton
                                    icon={RotateCcw}
                                    label={isZh ? '还原' : 'Reset'}
                                    onClick={() => handleResetCorrection(entry.id)}
                                    disabled={savingId === entry.id}
                                  />
                                )}
                              </>
                            )}
                            {copiedId === entry.id && (
                              <span className="text-[11px] text-success">
                                {isZh ? '已复制' : 'Copied'}
                              </span>
                            )}
                          </div>
                        </div>
                      </motion.div>
                    )
                  })}
                </div>
              </div>
            ))}
          </AnimatePresence>
        )}
      </div>

      {history.length > 0 && (
        <div className="px-5 py-3 border-t border-border">
          <motion.button
            onClick={handleClear}
            whileHover={{ y: -1 }}
            whileTap={{ y: 0 }}
            transition={spring.jellyGentle}
            className="flex items-center justify-center gap-1.5 w-full py-2 text-[12px] text-text-tertiary hover:text-error rounded-[10px] cursor-pointer transition-colors jelly-btn"
          >
            <Trash2 size={12} />
            {isZh ? '清空所有历史记录' : 'Clear All History'}
          </motion.button>
        </div>
      )}
    </div>
  )
}

function InsightCard({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="jelly-card ui-bubble-card rounded-[14px] border border-border bg-bg-primary/70 px-3 py-3 space-y-2">
      <p className="app-card-title">{title}</p>
      {children}
    </div>
  )
}

function PanelTabButton({
  active,
  label,
  onClick,
}: {
  active: boolean
  label: string
  onClick: () => void
}) {
  return (
    <button
      onClick={onClick}
      className="app-pill-button px-3 py-1.5 text-[11px]"
      data-active={active}
    >
      {label}
    </button>
  )
}

function RangePresetButton({
  active,
  label,
  onClick,
}: {
  active: boolean
  label: string
  onClick: () => void
}) {
  return (
    <button
      onClick={onClick}
      className="app-pill-button px-3 py-1.5 text-[11px]"
      data-active={active}
    >
      {label}
    </button>
  )
}

function ArchiveList({
  archives,
  isZh,
  onCopy,
}: {
  archives: CorpusInsights['recent_daily_archives']
  isZh: boolean
  onCopy: (text: string) => void
}) {
  if (archives.length === 0) {
    return (
      <p className="text-[12px] text-text-tertiary">
        {isZh ? '还没有可归档的完整原文。' : 'No verbatim archives yet.'}
      </p>
    )
  }

  return (
    <div className="space-y-3">
      {archives.map((archive) => (
        <div
          key={`${archive.period}-${archive.key}`}
          className="jelly-card ui-bubble-card-subtle rounded-[14px] border border-border bg-bg-primary/80 px-3 py-3 space-y-3"
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <p className="text-[12px] font-medium text-text-primary">{archive.label}</p>
              <p className="text-[11px] text-text-tertiary">
                {isZh ? '条数' : 'Entries'} {archive.entry_count} · {isZh ? '字符数' : 'Characters'}{' '}
                {archive.total_characters}
              </p>
            </div>
            <button
              onClick={() => onCopy(archive.full_text)}
              className="app-inline-action px-2 py-1.5 text-[11px] text-text-tertiary hover:text-accent hover:bg-bg-secondary"
            >
              <Copy size={12} />
              <span>{isZh ? '复制原文' : 'Copy text'}</span>
            </button>
          </div>

          <div className="space-y-2">
            <DigestLine
              label={isZh ? '来源应用' : 'Apps'}
              value={archive.source_apps.join(' / ')}
            />
            <DigestLine
              label={isZh ? '语言' : 'Languages'}
              value={archive.language_breakdown
                .map((item) => `${formatLanguageLabel(item.language, isZh)} ${item.count}`)
                .join(' / ')}
            />
          </div>

          <div className="rounded-[10px] bg-bg-secondary/60 px-3 py-3">
            <p className="max-h-[220px] overflow-hidden whitespace-pre-wrap text-[12px] leading-relaxed text-text-primary">
              {archive.full_text}
            </p>
          </div>
        </div>
      ))}
    </div>
  )
}

function TagList<T>({
  items,
  renderItem,
  emptyLabel,
  compact = false,
}: {
  items: T[]
  renderItem: (item: T) => string
  emptyLabel: string
  compact?: boolean
}) {
  if (items.length === 0) {
    return emptyLabel ? <p className="text-[12px] text-text-tertiary">{emptyLabel}</p> : null
  }

  return (
    <div className={`flex flex-wrap gap-2 ${compact ? 'justify-end' : ''}`}>
      {items.map((item, index) => (
        <span
          key={`${renderItem(item)}-${index}`}
          className="rounded-full bg-accent/10 px-2.5 py-1 text-[11px] text-accent"
        >
          {renderItem(item)}
        </span>
      ))}
    </div>
  )
}

function DigestLine({ label, value }: { label: string; value: string }) {
  if (!value) {
    return null
  }

  return (
    <p className="text-[12px] text-text-secondary">
      <span className="text-text-primary font-medium">{label}</span>
      {' · '}
      {value}
    </p>
  )
}

function IconButton({
  icon: Icon,
  label,
  onClick,
  disabled = false,
}: {
  icon: typeof Copy
  label: string
  onClick: () => void
  disabled?: boolean
}) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className="app-inline-action bg-transparent border-none cursor-pointer px-2 py-1.5 text-[11px] text-text-tertiary hover:text-accent hover:bg-bg-primary"
      aria-label={label}
    >
      <Icon size={12} />
      <span>{label}</span>
    </button>
  )
}

function toDateInputValue(date: Date): string {
  const year = date.getFullYear()
  const month = `${date.getMonth() + 1}`.padStart(2, '0')
  const day = `${date.getDate()}`.padStart(2, '0')
  return `${year}-${month}-${day}`
}
