import { Check, Crown, Cpu, KeyRound, Mic, Sparkles } from 'lucide-react'
import { useAuthStore } from '../../stores/authStore'

const RECIPES = [
  {
    title: 'One-key OpenAI setup',
    icon: KeyRound,
    summary: 'Use one OpenAI API key for both transcription and polish.',
    steps: [
      'STT provider: OpenAI Whisper',
      'LLM provider: OpenAI',
      'Paste the same OpenAI API key into both fields',
      'Best when you want the simplest working pipeline',
    ],
  },
  {
    title: 'Low-cost cloud setup',
    icon: Sparkles,
    summary: 'Pair an economical STT provider with DeepSeek for polish.',
    steps: [
      'STT provider: Groq Whisper or OpenAI Whisper',
      'LLM provider: DeepSeek',
      'Add the STT key and DeepSeek key separately',
      'Best when recurring cost matters more than simplicity',
    ],
  },
  {
    title: 'Fully local setup',
    icon: Cpu,
    summary: 'Run your own local stack without relying on a hosted LLM.',
    steps: [
      'LLM provider: Ollama',
      'Base URL: http://localhost:11434/v1',
      'STT provider: any Whisper-compatible local endpoint',
      'Best when privacy and local control matter most',
    ],
  },
] as const

export function UpgradePage() {
  const { plan } = useAuthStore()

  return (
    <div className="bg-bg-primary px-6 py-8">
      <div className="mx-auto max-w-[1120px] space-y-6">
        <section className="jelly-card ui-bubble-card rounded-[22px] border border-border bg-bg-primary px-6 py-6 shadow-sm">
          <div className="flex flex-wrap items-start justify-between gap-4">
            <div className="max-w-[720px] space-y-4">
              <div className="inline-flex items-center gap-2 rounded-full border border-border bg-bg-secondary px-3 py-2 text-[12px] font-medium tracking-[0.01em] text-text-secondary">
                <Crown size={14} className="text-accent" />
                BYOK guide
              </div>
              <div className="space-y-3">
                <h1 className="text-[22px] font-semibold leading-[1.32] tracking-[-0.018em] text-text-primary md:text-[25px]">
                  Keep the same workflow. Choose the providers that fit your cost, privacy, and
                  model stack.
                </h1>
                <p className="app-body-copy max-w-[680px] text-[14px] leading-[1.8]">
                  This local-first edition keeps the VoiceSlate experience unchanged while moving
                  speech and LLM cost under your own control. Start with the simplest route, then
                  switch providers only when you need to.
                </p>
              </div>
            </div>

            <div className="flex flex-wrap gap-2">
              <span
                className="app-pill-button px-3 py-1.5 text-[12px]"
                data-active={plan === 'pro'}
              >
                {plan === 'pro' ? 'Pro active' : 'Free tier'}
              </span>
              <span className="app-pill-button px-3 py-1.5 text-[12px]">Prompt-ready output</span>
              <span className="app-pill-button px-3 py-1.5 text-[12px]">Local-first memory</span>
            </div>
          </div>
        </section>

        <section className="grid gap-4 lg:grid-cols-[1.05fr_0.95fr]">
          <div className="jelly-card ui-bubble-card rounded-[20px] border border-border bg-bg-primary px-6 py-5 shadow-sm">
            <h2 className="app-section-title text-text-primary">Important note</h2>
            <div className="mt-4 flex items-start gap-3">
              <Mic size={18} className="mt-0.5 shrink-0 text-accent" />
              <p className="app-body-copy">
                DeepSeek is an LLM provider, not a speech-to-text provider. If you want DeepSeek
                polish, you still need an STT provider such as OpenAI Whisper, Groq Whisper,
                Deepgram, or a compatible local endpoint.
              </p>
            </div>
          </div>

          <div className="jelly-card ui-bubble-card rounded-[20px] border border-border bg-bg-secondary/60 px-6 py-5 shadow-sm">
            <h2 className="app-section-title text-text-primary">Product stance</h2>
            <p className="app-body-copy mt-3">
              Free is meant to prove the workflow. Pro is for people who want higher limits and a
              cleaner daily-driver setup, not a different product philosophy.
            </p>
          </div>
        </section>

        <section className="grid gap-4 md:grid-cols-3">
          {RECIPES.map(({ title, icon: Icon, summary, steps }) => (
            <article
              key={title}
              className="jelly-card ui-bubble-card rounded-[20px] border border-border bg-bg-primary px-5 py-5 shadow-sm"
            >
              <div className="flex items-center gap-2 text-text-primary">
                <Icon size={16} className="text-accent" />
                <h2 className="app-subsection-title">{title}</h2>
              </div>
              <p className="app-body-copy mt-3">{summary}</p>
              <div className="mt-5 space-y-3 border-t border-border pt-4">
                {steps.map((step) => (
                  <div key={step} className="flex items-start gap-2.5">
                    <Check size={14} className="mt-1 shrink-0 text-accent" />
                    <span className="app-body-copy !text-text-primary">{step}</span>
                  </div>
                ))}
              </div>
            </article>
          ))}
        </section>

        <section className="grid gap-4 lg:grid-cols-[1.05fr_0.95fr]">
          <div className="jelly-card ui-bubble-card rounded-[20px] border border-border bg-bg-primary px-6 py-5 shadow-sm">
            <h2 className="app-section-title text-text-primary">Recommended first test</h2>
            <p className="app-body-copy mt-3">
              If you want to validate the product quickly, begin with OpenAI Whisper for STT and
              OpenAI for the LLM. Once the full loop is stable, swap only the LLM to DeepSeek and
              keep the rest of the workflow unchanged.
            </p>
            <div className="mt-4 flex flex-wrap gap-2">
              <span className="app-pill-button px-3 py-1.5 text-[12px]">
                Fastest validation path
              </span>
              <span className="app-pill-button px-3 py-1.5 text-[12px]">Lowest setup risk</span>
              <span className="app-pill-button px-3 py-1.5 text-[12px]">Easy to compare later</span>
            </div>
          </div>

          <div className="jelly-card ui-bubble-card rounded-[20px] border border-border bg-bg-secondary/60 px-6 py-5 shadow-sm">
            <h2 className="app-section-title text-text-primary">What stays true either way</h2>
            <div className="mt-3 space-y-3">
              <p className="app-body-copy">
                VoiceSlate still behaves like one product even when the providers change. The input
                flow, archives, memory center, and screenshot layer stay consistent.
              </p>
              <p className="app-body-copy">
                That means your provider decision should be about economics and privacy posture, not
                about learning a different app every time you switch models.
              </p>
            </div>
          </div>
        </section>
      </div>
    </div>
  )
}
