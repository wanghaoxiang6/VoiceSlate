import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { render, screen, fireEvent, waitFor, cleanup } from '@testing-library/react'
import { SttPane } from '../SttPane'
import * as tauri from '../../../lib/tauri'

// Mock Tauri
vi.mock('../../../lib/tauri')

// Mock i18n
vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => {
      const translations: Record<string, string> = {
        'settings.provider': 'Provider',
        'settings.apiKey': 'API Key',
        'settings.test': 'Test',
        'settings.enterApiKey': 'Enter API Key',
        'settings.connectionSuccess': 'Connection successful',
        'settings.connectionFailed': 'Connection failed',
        'settings.connectionFailedConfig': 'Connection failed, please check your config',
        'settings.volcengineCredentialHint':
          'Volcengine speech recognition uses OpenSpeech ASR credentials.',
        'settings.volcengineCredentialHelp':
          'For Volcengine STT, use the OpenSpeech ASR key from the speech console.',
        'settings.volcengineNetworkHelp':
          'VoiceSlate could not reach the Volcengine OpenSpeech endpoint.',
        'settings.storedLocally': 'Stored locally',
        'settings.sttLanguage': 'STT Language',
        'settings.cloudSttPro': 'Cloud STT (Pro)',
        'settings.sttSignInHint': 'Sign in to use cloud STT',
        'settings.sttUpgradeHint': 'Upgrade to Pro to use cloud STT',
        'settings.sttProActive': 'Cloud STT active',
      }
      return translations[key] || key
    },
  }),
}))

// Mock stores
const mockAppStore = {
  config: {
    stt_provider: 'deepgram' as string,
    stt_api_key: '',
    stt_language: 'en',
    audio_input_device: '',
    stt_corrections: [],
    voice_profile_enabled: false,
    voice_profile_min_duration_seconds: 3,
    voice_profile_min_quality_score: 0.65,
  },
  updateConfig: vi.fn(),
  setSavedConfig: vi.fn(),
  sttTestStatus: 'idle' as 'idle' | 'testing' | 'success' | 'error',
  setSttTestStatus: vi.fn(),
  sttLatencyMs: null as number | null,
  setSttLatencyMs: vi.fn(),
}

const mockAuthStore = {
  user: null as any,
  plan: null as any,
}

vi.mock('../../../stores/appStore', () => ({
  useAppStore: (selector: any) => {
    if (typeof selector === 'function') {
      return selector(mockAppStore)
    }
    return mockAppStore
  },
}))

vi.mock('../../../stores/authStore', () => ({
  useAuthStore: (selector: any) => {
    if (typeof selector === 'function') {
      return selector(mockAuthStore)
    }
    return mockAuthStore
  },
}))

describe('SttPane', () => {
  beforeEach(() => {
    // Reset mock store state
    mockAppStore.config = {
      ...mockAppStore.config,
      stt_provider: 'deepgram',
      stt_api_key: '',
      stt_language: 'en',
      audio_input_device: '',
    }
    mockAppStore.sttTestStatus = 'idle'
    mockAppStore.sttLatencyMs = null
    mockAuthStore.user = null
    mockAuthStore.plan = null

    // Clear all mock function calls
    vi.clearAllMocks()
    vi.mocked(tauri.getSttCorrectionSuggestions).mockResolvedValue([])
    vi.mocked(tauri.recoverSttApiKey).mockResolvedValue(null)
    vi.mocked(tauri.testSttConnection).mockResolvedValue(true)
    vi.mocked(tauri.benchSttConnection).mockResolvedValue(234)
    vi.mocked(tauri.listAudioInputDevices).mockResolvedValue(['麦克风 (USB Advanced Audio Device)'])
    vi.mocked(tauri.measureAudioInputHealth).mockResolvedValue({
      device_name: '麦克风 (USB Advanced Audio Device)',
      sample_rate: 48000,
      channels: 2,
      duration_ms: 5000,
      sample_count: 240000,
      peak: 0.1,
      rms: 0.03,
      peak_db: -20,
      rms_db: -30,
      non_silent_ratio: 0.2,
      verdict: 'ready',
      message: '麦克风音量足够，应该可以进行云端识别。',
    })
  })

  afterEach(() => {
    cleanup()
    vi.clearAllMocks()
  })

  describe('Provider selection', () => {
    it('renders provider dropdown with current value', () => {
      render(<SttPane />)
      const selects = screen.getAllByRole('combobox')
      const providerSelect = selects[0] // First select is provider
      expect(providerSelect).toHaveValue('deepgram')
    })

    it('updates config and resets state when provider changes', async () => {
      render(<SttPane />)
      const selects = screen.getAllByRole('combobox')
      const providerSelect = selects[0]

      fireEvent.change(providerSelect, { target: { value: 'assemblyai' } })

      expect(mockAppStore.updateConfig).toHaveBeenCalledWith({ stt_provider: 'assemblyai' })
      await waitFor(() => {
        expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('idle')
        expect(mockAppStore.setSttLatencyMs).toHaveBeenCalledWith(null)
      })
    })
  })

  describe('Cloud provider UI', () => {
    it('shows cloud info when provider is cloud and user not signed in', () => {
      mockAppStore.config.stt_provider = 'cloud'
      render(<SttPane />)
      expect(screen.getByText('Sign in to use cloud STT')).toBeInTheDocument()
    })

    it('shows upgrade hint when user is signed in but not pro', () => {
      mockAppStore.config.stt_provider = 'cloud'
      mockAuthStore.user = { id: '1', email: 'test@example.com' }
      mockAuthStore.plan = 'free'

      render(<SttPane />)
      expect(screen.getByText('Upgrade to Pro to use cloud STT')).toBeInTheDocument()
    })

    it('shows active status when user is pro', () => {
      mockAppStore.config.stt_provider = 'cloud'
      mockAuthStore.user = { id: '1', email: 'test@example.com' }
      mockAuthStore.plan = 'pro'

      render(<SttPane />)
      expect(screen.getByText('Cloud STT active')).toBeInTheDocument()
    })

    it('hides API key input when provider is cloud', () => {
      mockAppStore.config.stt_provider = 'cloud'

      const { container } = render(<SttPane />)
      const inputs = container.querySelectorAll('input[placeholder="Enter API Key"]')
      expect(inputs.length).toBe(0)
    })
  })

  describe('API Key input', () => {
    it('renders API key input with current value', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      const { container } = render(<SttPane />)
      const input = container.querySelector(
        'input[placeholder="Enter API Key"]',
      ) as HTMLInputElement
      expect(input.value).toBe('sk-test123')
      expect(input.type).toBe('password')
    })

    it('updates config and resets test state when API key changes', () => {
      const { container } = render(<SttPane />)
      const input = container.querySelector(
        'input[placeholder="Enter API Key"]',
      ) as HTMLInputElement

      fireEvent.change(input, { target: { value: 'sk-new-key' } })

      expect(mockAppStore.updateConfig).toHaveBeenCalledWith({ stt_api_key: 'sk-new-key' })
      expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('idle')
      expect(mockAppStore.setSttLatencyMs).toHaveBeenCalledWith(null)
    })
  })

  describe('Test button and latency display', () => {
    it('test button stays enabled when API key is empty so saved keys can be recovered', () => {
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      const button = buttons[0]
      expect(button).not.toBeDisabled()
    })

    it('test button is enabled when API key is present', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      const button = buttons[0]
      expect(button).not.toBeDisabled()
    })

    it('test button is disabled during testing', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'testing'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      const button = buttons[0]
      expect(button).toBeDisabled()
    })

    it('tests connectivity before benchmarking on test button click', async () => {
      const mockTestStt = vi.mocked(tauri.testSttConnection)
      const mockBenchStt = vi.mocked(tauri.benchSttConnection)

      mockAppStore.config.stt_api_key = 'sk-test123'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      const button = buttons[0]

      fireEvent.click(button)

      await waitFor(() => {
        expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('testing')
        expect(mockAppStore.setSttLatencyMs).toHaveBeenCalledWith(null)
      })

      await waitFor(() => {
        expect(mockTestStt).toHaveBeenCalledWith('sk-test123', 'deepgram')
      })

      await waitFor(() => {
        expect(mockBenchStt).toHaveBeenCalledWith('sk-test123', 'deepgram')
      })
    })

    it('shows error without benchmarking when connectivity test fails', async () => {
      vi.mocked(tauri.testSttConnection).mockResolvedValue(false)
      const mockBenchStt = vi.mocked(tauri.benchSttConnection)

      mockAppStore.config.stt_api_key = 'sk-test123'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      fireEvent.click(buttons[0])

      await waitFor(() => {
        expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('error')
      })
      expect(mockBenchStt).not.toHaveBeenCalled()
    })

    it('shows Volcengine credential guidance for Volcengine providers', () => {
      mockAppStore.config.stt_provider = 'volcengine-flash'

      render(<SttPane />)

      expect(
        screen.getByText('Volcengine speech recognition uses OpenSpeech ASR credentials.'),
      ).toBeInTheDocument()
    })

    it('shows Volcengine-specific help when connectivity test throws', async () => {
      vi.mocked(tauri.testSttConnection).mockRejectedValue(new Error('invalid access key'))

      mockAppStore.config.stt_provider = 'volcengine-standard'
      mockAppStore.config.stt_api_key = 'ark-llm-key'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      fireEvent.click(buttons[0])

      await waitFor(() => {
        expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('error')
      })
      expect(
        await screen.findByText(/For Volcengine STT, use the OpenSpeech ASR key/),
      ).toBeInTheDocument()
      expect(screen.getByText(/invalid access key/)).toBeInTheDocument()
    })

    it('shows Volcengine network help for request transport failures', async () => {
      vi.mocked(tauri.testSttConnection).mockRejectedValue(
        new Error(
          'error sending request for url (https://openspeech.bytedance.com/api/v3/auc/bigmodel/recognize/flash)',
        ),
      )

      mockAppStore.config.stt_provider = 'volcengine-flash'
      mockAppStore.config.stt_api_key = 'valid-app-key'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      fireEvent.click(buttons[0])

      expect(
        await screen.findByText(/VoiceSlate could not reach the Volcengine OpenSpeech endpoint/),
      ).toBeInTheDocument()
      expect(screen.queryByText(/For Volcengine STT/)).not.toBeInTheDocument()
    })

    it('keeps success state when benchmark fails after connectivity succeeds', async () => {
      vi.mocked(tauri.testSttConnection).mockResolvedValue(true)
      vi.mocked(tauri.benchSttConnection).mockRejectedValue(new Error('timeout'))

      mockAppStore.config.stt_api_key = 'sk-test123'
      render(<SttPane />)
      const buttons = screen.getAllByRole('button', { name: /test/i })
      fireEvent.click(buttons[0])

      await waitFor(() => {
        expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('success')
      })
    })

    it('displays latency in milliseconds when test succeeds', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'success'
      mockAppStore.sttLatencyMs = 234

      render(<SttPane />)
      expect(screen.getByText('234ms')).toBeInTheDocument()
    })

    it('displays generic success message when latency is null', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'success'
      mockAppStore.sttLatencyMs = null

      render(<SttPane />)
      expect(screen.getByText('Connection successful')).toBeInTheDocument()
    })

    it('shows error state UI', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'error'

      render(<SttPane />)
      expect(screen.getByText('Connection failed, please check your config')).toBeInTheDocument()
    })

    it('does not display latency when status is error', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'error'
      mockAppStore.sttLatencyMs = 234

      render(<SttPane />)
      expect(screen.queryByText('234ms')).not.toBeInTheDocument()
      expect(screen.getByText('Connection failed, please check your config')).toBeInTheDocument()
    })
  })

  describe('Language selection', () => {
    it('renders language dropdown with current value', () => {
      render(<SttPane />)
      const selects = screen.getAllByRole('combobox')
      const languageSelect = selects[2] // Provider, microphone, then language
      expect(languageSelect).toHaveValue('en')
    })

    it('updates config when language changes', () => {
      render(<SttPane />)
      const selects = screen.getAllByRole('combobox')
      const languageSelect = selects[2]

      fireEvent.change(languageSelect, { target: { value: 'zh' } })

      expect(mockAppStore.updateConfig).toHaveBeenCalledWith({ stt_language: 'zh' })
    })
  })

  describe('Integration: state reset on config changes', () => {
    it('resets latency when API key changes after successful test', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'success'
      mockAppStore.sttLatencyMs = 234

      const { container } = render(<SttPane />)

      // Verify latency is displayed
      expect(screen.getByText('234ms')).toBeInTheDocument()

      // Change API key
      const input = container.querySelector(
        'input[placeholder="Enter API Key"]',
      ) as HTMLInputElement
      fireEvent.change(input, { target: { value: 'sk-new-key' } })

      // Verify state was reset
      expect(mockAppStore.setSttLatencyMs).toHaveBeenCalledWith(null)
      expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('idle')
    })

    it('resets latency when provider changes after successful test', () => {
      mockAppStore.config.stt_api_key = 'sk-test123'
      mockAppStore.sttTestStatus = 'success'
      mockAppStore.sttLatencyMs = 234

      render(<SttPane />)

      // Change provider
      const selects = screen.getAllByRole('combobox')
      const providerSelect = selects[0]
      fireEvent.change(providerSelect, { target: { value: 'assemblyai' } })

      // Verify state was reset
      expect(mockAppStore.setSttLatencyMs).toHaveBeenCalledWith(null)
      expect(mockAppStore.setSttTestStatus).toHaveBeenCalledWith('idle')
    })
  })
})

describe('稳定版和成长版的语音设置', () => {
  it('使用统一服务时保留纠错确认与可选声纹开关', async () => {
    mockAppStore.config.stt_provider = 'cloud-opus'
    const item = {
      id: 1,
      wrong_text: '语因',
      correct_text: '语音',
      source_count: 1,
      status: 'pending',
      created_at: '',
      updated_at: '',
      last_seen_at: '',
    }
    vi.mocked(tauri.getSttCorrectionSuggestions).mockResolvedValueOnce([item]).mockResolvedValue([])
    vi.mocked(tauri.markSttCorrectionSuggestion).mockClear()
    render(<SttPane />)
    expect(screen.getByDisplayValue('Cloud Opus')).toBeTruthy()
    expect(screen.getByText('settings.voiceProfileSlot')).toBeTruthy()
    expect(await screen.findByText('语因')).toBeTruthy()
    expect(tauri.markSttCorrectionSuggestion).not.toHaveBeenCalled()
    fireEvent.click(screen.getByText('忽略'))
    await waitFor(() =>
      expect(tauri.markSttCorrectionSuggestion).toHaveBeenCalledWith(1, 'ignored'),
    )
    cleanup()
  })
})
