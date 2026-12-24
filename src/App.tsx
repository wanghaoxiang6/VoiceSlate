import { useEffect, useState } from 'react'
import i18n from './i18n'
import { useTauriEvents } from './hooks/useTauriEvents'
import { useTheme } from './hooks/useTheme'
import { useAppStore, type AppConfig } from './stores/appStore'
import { useAuthStore } from './stores/authStore'
import { useRoute } from './lib/router'
import {
  loadOnboardingCompleted,
  getConfig,
  getHistory,
  getHistoryStats,
  getDictionary,
  checkAccessibilityPermission,
} from './lib/tauri'
import { initDeepLinkListener } from './lib/deep-link'
import { LLM_DEFAULT_CONFIG } from './lib/constants'
import { Capsule } from './components/Capsule'
import { Settings } from './components/Settings'
import { History } from './components/History'
import { Onboarding } from './components/Onboarding'
import { MainLayout } from './components/MainLayout'
import { HomePage } from './components/HomePage'
import { UpgradePage } from './components/UpgradePage'
import { AccountPage } from './components/AccountPage'
import { ScreenshotOverlay } from './components/ScreenshotOverlay'
import { ToastContainer } from './components/Toast'
import { ChildPetApp } from './components/ChildPet'
import { ChildVoiceExperiment } from './components/Experiments/ChildVoice'

function applyDocumentLanguage(uiLanguage: string) {
  const normalized = uiLanguage === 'zh' ? 'zh-CN' : 'en'
  document.documentElement.lang = normalized
  document.documentElement.setAttribute('data-ui-language', uiLanguage)
}

function normalizeConfig(config: AppConfig): AppConfig {
  const next = { ...config }

  if (!next.llm_base_url || next.llm_base_url.includes('/api/proxy')) {
    const defaults = LLM_DEFAULT_CONFIG[next.llm_provider] ?? LLM_DEFAULT_CONFIG.openai
    next.llm_base_url = defaults.baseUrl
    if (!next.llm_model || next.llm_model === 'default') {
      next.llm_model = defaults.model
    }
  }

  if (next.llm_provider === 'deepseek' && next.llm_model === 'deepseek-chat') {
    next.llm_model = LLM_DEFAULT_CONFIG.deepseek.model
  }

  if (!next.prompt_mode) {
    next.prompt_mode = 'direct'
  }
  if (!next.prompt_role) {
    next.prompt_role = 'default'
  }

  if (!next.translate_hotkey) {
    next.translate_hotkey =
      navigator.platform.toUpperCase().indexOf('MAC') >= 0 ? 'Alt+1' : 'Ctrl+Shift+1'
  }
  if (!next.prompt_hotkey) {
    next.prompt_hotkey =
      navigator.platform.toUpperCase().indexOf('MAC') >= 0 ? 'Alt+2' : 'Ctrl+Shift+2'
  }
  if (!next.ask_hotkey) {
    next.ask_hotkey =
      navigator.platform.toUpperCase().indexOf('MAC') >= 0 ? 'Alt+3' : 'Ctrl+Shift+3'
  }
  if (!next.screenshot_hotkey) {
    next.screenshot_hotkey =
      navigator.platform.toUpperCase().indexOf('MAC') >= 0 ? 'Alt+4' : 'Ctrl+Shift+4'
  }
  if (!next.stop_hotkey) {
    next.stop_hotkey =
      navigator.platform.toUpperCase().indexOf('MAC') >= 0 ? 'Alt+/' : next.hotkey || 'AltRight'
  }
  if (typeof next.auto_intent_enabled !== 'boolean') {
    next.auto_intent_enabled = false
  }
  if (typeof next.long_term_memory_enabled !== 'boolean') {
    next.long_term_memory_enabled = true
  }
  if (typeof next.project_memory_enabled !== 'boolean') {
    next.project_memory_enabled = true
  }
  if (typeof next.ai_memory_summary_enabled !== 'boolean') {
    next.ai_memory_summary_enabled = true
  }
  if (typeof next.voice_identity_enabled !== 'boolean') {
    next.voice_identity_enabled = true
  }
  if (!next.voice_sync_mode) {
    next.voice_sync_mode = 'local_only'
  }

  return next
}

function hasUsableLocalSetup(config: AppConfig): boolean {
  return (
    config.stt_provider !== 'local-whisper' &&
    config.stt_api_key.trim() !== '' &&
    config.stt_api_key.trim() !== 'local-whisper' &&
    config.llm_api_key.trim() !== ''
  )
}

function CapsuleApp() {
  useTauriEvents()
  useTheme()

  const setConfig = useAppStore((s) => s.setConfig)

  useEffect(() => {
    getConfig()
      .then((config) => {
        const normalized = normalizeConfig(config)
        setConfig(normalized)
        if (normalized.ui_language && normalized.ui_language !== i18n.language) {
          i18n.changeLanguage(normalized.ui_language)
          localStorage.setItem('ui_language', normalized.ui_language)
        }
      })
      .catch((e) => {
        console.error('Failed to load config in capsule:', e)
      })
  }, [setConfig])

  return <Capsule />
}

function CaptureApp() {
  useTheme()
  const setConfig = useAppStore((s) => s.setConfig)

  useEffect(() => {
    getConfig()
      .then((config) => {
        setConfig(normalizeConfig(config))
      })
      .catch((error) => {
        console.error('Failed to load config in capture window:', error)
      })
  }, [setConfig])

  return <ScreenshotOverlay />
}

function ChildPetShell() {
  useTheme()

  return <ChildPetApp />
}

function MainApp() {
  useTauriEvents()
  useTheme()

  const onboardingCompleted = useAppStore((s) => s.onboardingCompleted)
  const setOnboardingCompleted = useAppStore((s) => s.setOnboardingCompleted)
  const setConfig = useAppStore((s) => s.setConfig)
  const setSavedConfig = useAppStore((s) => s.setSavedConfig)
  const setHistory = useAppStore((s) => s.setHistory)
  const setHistoryStats = useAppStore((s) => s.setHistoryStats)
  const setDictionary = useAppStore((s) => s.setDictionary)
  const setAccessibilityTrusted = useAppStore((s) => s.setAccessibilityTrusted)
  const [loaded, setLoaded] = useState(false)
  const [loadError, setLoadError] = useState(false)
  const { route } = useRoute()

  useEffect(() => {
    loadOnboardingCompleted().then(async (done) => {
      try {
        const config = await getConfig()
        const normalized = normalizeConfig(config)
        const setupDone = done || hasUsableLocalSetup(normalized)
        setOnboardingCompleted(setupDone)
        setConfig(normalized)
        setSavedConfig(normalized)

        if (setupDone) {
          const [history, historyStats, dictionary] = await Promise.all([
            getHistory(200, 0),
            getHistoryStats(),
            getDictionary(),
          ])
          setHistory(history)
          setHistoryStats(historyStats)
          setDictionary(dictionary)
          if (navigator.platform.toUpperCase().indexOf('MAC') >= 0) {
            checkAccessibilityPermission().then((trusted) => {
              setAccessibilityTrusted(trusted)
            })
          }
          if (normalized.ui_language && normalized.ui_language !== i18n.language) {
            i18n.changeLanguage(normalized.ui_language)
            localStorage.setItem('ui_language', normalized.ui_language)
          }
        }
      } catch (e) {
        console.error('Failed to load initial data:', e)
        setOnboardingCompleted(done)
        setLoadError(true)
      }
      setLoaded(true)
    })

    useAuthStore.getState().initialize()
    initDeepLinkListener()
  }, [
    setOnboardingCompleted,
    setConfig,
    setSavedConfig,
    setHistory,
    setHistoryStats,
    setDictionary,
    setAccessibilityTrusted,
  ])

  const user = useAuthStore((s) => s.user)
  const [scopeVersion, bumpScope] = useState(0)
  useEffect(() => {
    let active = true
    let seq = 0
    const sync = () => {
      const current = ++seq
      setHistory([])
      setHistoryStats(useAppStore.getInitialState().historyStats)
      bumpScope((v) => v + 1)
      void Promise.all([getHistory(200, 0), getHistoryStats()])
        .then(([h, stats]) => {
          if (active && seq === current) {
            setHistory(h)
            setHistoryStats(stats)
          }
        })
        .catch(() => {})
    }
    window.addEventListener('vs-account-synced', sync)
    return () => {
      active = false
      window.removeEventListener('vs-account-synced', sync)
    }
  }, [setHistory, setHistoryStats])

  useEffect(() => {
    if (!loaded || !user) return

    let lastRefresh = 0
    const throttledRefresh = () => {
      const now = Date.now()
      const { checkoutPending } = useAuthStore.getState()
      if (!checkoutPending && now - lastRefresh < 30_000) return
      lastRefresh = now
      useAuthStore.getState().refreshSubscription()
    }

    const interval = setInterval(
      () => {
        lastRefresh = Date.now()
        useAuthStore.getState().refreshSubscription()
      },
      5 * 60 * 1000,
    )

    window.addEventListener('focus', throttledRefresh)

    return () => {
      clearInterval(interval)
      window.removeEventListener('focus', throttledRefresh)
    }
  }, [loaded, user])

  if (!loaded) {
    return (
      <div className="flex items-center justify-center h-screen">
        <span className="text-text-tertiary text-[13px]">Loading...</span>
      </div>
    )
  }

  if (loadError) {
    return (
      <div className="flex flex-col items-center justify-center h-screen gap-3">
        <span className="text-error text-[13px]">Failed to load application data.</span>
        <button
          onClick={() => window.location.reload()}
          className="px-4 py-2 bg-accent text-white rounded-[10px] text-[13px] border-none cursor-pointer hover:bg-accent-hover transition-colors"
        >
          Retry
        </button>
      </div>
    )
  }

  if (!onboardingCompleted) return <Onboarding />

  return (
    <MainLayout>
      {route === 'home' && <HomePage key={scopeVersion} />}
      {route === 'settings' && <Settings />}
      {route === 'history' && <History key={scopeVersion} />}
      {route === 'upgrade' && <UpgradePage />}
      {route === 'account' && <AccountPage />}
      {route === 'experiments/child-slot' && <ChildVoiceExperiment />}
      <ToastContainer />
    </MainLayout>
  )
}

function App() {
  const uiLanguage = useAppStore((s) => s.config.ui_language)

  useEffect(() => {
    applyDocumentLanguage(uiLanguage)
  }, [uiLanguage])

  if (window.location.hash === '#capsule') return <CapsuleApp />
  if (window.location.hash.startsWith('#capture')) return <CaptureApp />
  if (window.location.hash === '#child-pet') return <ChildPetShell />
  return <MainApp />
}

export default App
