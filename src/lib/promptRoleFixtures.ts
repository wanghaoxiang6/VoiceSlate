export interface PromptRoleFixture {
  id: string
  role: 'software_engineer' | 'product_manager' | 'qa' | 'researcher'
  title: string
  spokenInput: string
  recommendedMode: 'codex' | 'claude' | 'structured'
  expectedFocus: string[]
  regressionChecks: string[]
}

export const PROMPT_ROLE_FIXTURES: PromptRoleFixture[] = [
  {
    id: 'software-engineer-login-timeout',
    role: 'software_engineer',
    title: '软件工程师：登录超时排查',
    spokenInput:
      '帮我整理成给 Codex 的 prompt。我们最近登录接口偶尔超时，主要发生在用户切换网络以后。请检查前端重试、token 刷新和超时提示，不要改动支付相关代码，最后跑测试并告诉我怎么验证。',
    recommendedMode: 'codex',
    expectedFocus: [
      '保留故障现象、触发条件和受影响范围',
      '明确不要改动支付相关代码',
      '输出里出现验证方式和测试要求',
      '任务语气偏执行，不要只停留在讨论层',
    ],
    regressionChecks: [
      '不要丢失“切换网络以后”这个复现线索',
      '不要把“不要改动支付相关代码”弱化成建议',
      '不要把任务改写成泛泛的性能优化',
    ],
  },
  {
    id: 'product-manager-homework-app',
    role: 'product_manager',
    title: '产品经理：儿童作业批改软件',
    spokenInput:
      '帮我生成一个适合 Claude 的 prompt。我想做一个给小学生批改作业的软件，最好支持拍照识别、家长查看结果和老师布置任务。请先帮我梳理目标用户、核心流程、最小可行版本和风险。',
    recommendedMode: 'claude',
    expectedFocus: [
      '强调目标用户、使用场景和成功标准',
      '把 MVP 范围和非目标写清楚',
      '突出家长、老师、小学生三类角色差异',
      '输出更偏产品分析而不是直接写代码',
    ],
    regressionChecks: [
      '不要把需求改写成纯技术实现清单',
      '不要遗漏风险和 MVP 边界',
      '不要凭空扩写没有提到的商业模式',
    ],
  },
  {
    id: 'qa-auto-polish-regression',
    role: 'qa',
    title: '测试 / QA：30 秒自动润色回归',
    spokenInput:
      '请帮我整理成测试排查 prompt。现在语音输入大概 30 秒就会自动开始润色，但用户其实还没说完。请帮我写出复现步骤、预期结果、实际结果、可能影响范围，以及回归时需要重点测哪些场景。',
    recommendedMode: 'structured',
    expectedFocus: [
      '明确复现步骤、预期结果、实际结果',
      '补上影响范围和回归场景',
      '语言偏测试单和缺陷单风格',
      '结果里要出现边界情况和验证矩阵',
    ],
    regressionChecks: [
      '不要只给出笼统建议',
      '不要遗漏“用户还没说完就开始润色”这个核心现象',
      '不要把回归测试缩减成单一路径',
    ],
  },
  {
    id: 'researcher-stt-provider-comparison',
    role: 'researcher',
    title: '研究分析：STT 方案对比',
    spokenInput:
      '帮我生成一个研究型 prompt。请对比 Volcengine Standard、Volcengine Flash 和 Local Whisper 在速度、准确率、稳定性、成本和离线能力上的差异，并说明我们当前阶段应该优先选哪一个。',
    recommendedMode: 'claude',
    expectedFocus: [
      '列出对比维度和结论依据',
      '明确哪些判断是证据、哪些是推断',
      '给出当前阶段的推荐选择和理由',
      '保留不确定项，不要假装所有信息都已验证',
    ],
    regressionChecks: [
      '不要直接输出单一结论而没有比较过程',
      '不要省略成本和稳定性',
      '不要把未经验证的内容写成确定事实',
    ],
  },
]
