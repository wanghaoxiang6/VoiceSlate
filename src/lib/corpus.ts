import type { CorpusInsights, LanguageCount, TermCount, TopicCluster, WeightedLabel } from '../stores/appStore'

export function formatCorpusInsightsMarkdown(
  insights: CorpusInsights,
  isZh: boolean,
): string {
  const lines: string[] = []
  lines.push(`# ${isZh ? 'VoiceSlate 语料学习汇总' : 'VoiceSlate Corpus Digest'}`)
  lines.push('')
  lines.push(
    `${isZh ? '生成时间' : 'Generated at'}: ${formatDateTime(insights.last_updated_at)}`,
  )
  lines.push(
    `${isZh ? '语料条数' : 'Entries analyzed'}: ${insights.profile.total_entries}`,
  )
  lines.push('')
  lines.push(`## ${isZh ? '用户画像' : 'User profile'}`)
  lines.push('')
  lines.push(`- ${isZh ? '高频词' : 'Frequent terms'}: ${joinTerms(insights.profile.frequent_terms)}`)
  lines.push(
    `- ${isZh ? '思维倾向' : 'Thought patterns'}: ${joinLabels(insights.profile.thought_patterns)}`,
  )
  lines.push(
    `- ${isZh ? '语义偏好' : 'Semantic preferences'}: ${joinLabels(insights.profile.semantic_preferences)}`,
  )
  lines.push(
    `- ${isZh ? '语言分布' : 'Language breakdown'}: ${joinLanguages(insights.profile.language_breakdown, isZh)}`,
  )
  lines.push('')
  lines.push(`## ${isZh ? '话题簇' : 'Topic clusters'}`)
  lines.push('')
  for (const cluster of insights.profile.topic_clusters) {
    lines.push(`- ${cluster.label} (${cluster.score})`)
    if (cluster.sample_texts[0]) {
      lines.push(`  ${isZh ? '示例' : 'Example'}: ${cluster.sample_texts[0]}`)
    }
  }
  lines.push('')
  lines.push(`## ${isZh ? '最近每日汇总' : 'Recent daily summaries'}`)
  lines.push('')
  for (const summary of insights.recent_daily_summaries) {
    lines.push(`### ${summary.date}`)
    lines.push(`- ${isZh ? '条数' : 'Entries'}: ${summary.entry_count}`)
    lines.push(`- ${isZh ? '关键词' : 'Keywords'}: ${joinTerms(summary.top_terms)}`)
    lines.push(
      `- ${isZh ? '语言' : 'Languages'}: ${joinLanguages(summary.language_breakdown, isZh)}`,
    )
    if (summary.key_points.length > 0) {
      lines.push(`- ${isZh ? '要点' : 'Key points'}: ${summary.key_points.join(' / ')}`)
    }
    if (summary.todo_items.length > 0) {
      lines.push(`- ${isZh ? '待办' : 'Todos'}: ${summary.todo_items.join(' / ')}`)
    }
    if (summary.inspiration_cards.length > 0) {
      lines.push(
        `- ${isZh ? '灵感' : 'Inspiration'}: ${summary.inspiration_cards.join(' / ')}`,
      )
    }
    lines.push('')
  }

  if (insights.vocabulary_progress.length > 0) {
    lines.push(`## ${isZh ? '词汇进步' : 'Vocabulary progress'}`)
    lines.push('')
    for (const point of insights.vocabulary_progress) {
      lines.push(
        `- ${point.label}: ${isZh ? '词项' : 'tokens'} ${point.total_tokens}, ${isZh ? '去重词项' : 'unique'} ${point.unique_terms}, ${isZh ? '词汇多样性' : 'diversity'} ${point.lexical_diversity}`,
      )
    }
    lines.push('')
  }

  if (insights.recent_daily_archives.length > 0) {
    lines.push(`## ${isZh ? '最近原文归档' : 'Recent verbatim archives'}`)
    lines.push('')
    for (const archive of insights.recent_daily_archives.slice(0, 3)) {
      lines.push(`### ${archive.label}`)
      lines.push(
        `- ${isZh ? '条数' : 'Entries'}: ${archive.entry_count} | ${isZh ? '字符数' : 'Characters'}: ${archive.total_characters}`,
      )
      lines.push(`- ${isZh ? '应用' : 'Apps'}: ${archive.source_apps.join(' / ') || '-'}`)
      lines.push('')
      lines.push(archive.full_text)
      lines.push('')
    }
  }
  return lines.join('\n').trim()
}

export function formatDateTime(value: string): string {
  if (!value) return '-'
  return value.replace('T', ' ').slice(0, 16)
}

export function formatLanguageLabel(language: string, isZh: boolean): string {
  const normalized = language.toLowerCase()
  switch (normalized) {
    case 'zh':
      return isZh ? '中文' : 'Chinese'
    case 'en':
      return isZh ? '英文' : 'English'
    case 'ja':
      return isZh ? '日文' : 'Japanese'
    case 'ko':
      return isZh ? '韩文' : 'Korean'
    case 'other':
      return isZh ? '其他' : 'Other'
    default:
      return normalized.toUpperCase()
  }
}

function joinTerms(terms: TermCount[]): string {
  return terms.length > 0
    ? terms.map((term) => `${term.term} (${term.count})`).join('，')
    : '-'
}

function joinLabels(labels: WeightedLabel[]): string {
  return labels.length > 0
    ? labels.map((item) => `${item.label} (${item.score})`).join('，')
    : '-'
}

function joinLanguages(languages: LanguageCount[], isZh: boolean): string {
  return languages.length > 0
    ? languages
        .map((item) => `${formatLanguageLabel(item.language, isZh)} (${item.count})`)
        .join('，')
    : '-'
}

export function clusterKeywordLine(cluster: TopicCluster): string {
  return cluster.keywords.join(' / ')
}
