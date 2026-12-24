#[derive(Debug, Clone, Copy)]
pub struct SlotPrompt {
    pub slot: &'static str,
    pub question: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct SkillSpec {
    pub id: &'static str,
    pub title_prefix: &'static str,
    pub required_slots: &'static [&'static str],
    pub follow_up_questions: &'static [SlotPrompt],
    pub learning_hints: &'static [SlotPrompt],
    pub technical_suggestion: &'static str,
    pub implementation_steps: &'static str,
    pub acceptance_criteria: &'static str,
    pub depth_guidance: &'static str,
    pub child_output_guidelines: &'static str,
    pub default_assumptions: &'static str,
}

impl SkillSpec {
    pub fn follow_up_for_slot(&self, slot: &str) -> Option<&'static str> {
        let normalized = slot.trim();
        self.follow_up_questions
            .iter()
            .find(|item| item.slot == normalized || normalized.contains(item.slot))
            .map(|item| item.question)
    }

    pub fn learning_hint_for_slot(&self, slot: &str) -> Option<&'static str> {
        let normalized = slot.trim();
        self.learning_hints
            .iter()
            .find(|item| item.slot == normalized || normalized.contains(item.slot))
            .map(|item| item.question)
    }
}

const GAME_FOLLOW_UPS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "main_character",
        question: "这个故事里，谁来当主角？",
    },
    SlotPrompt {
        slot: "core_gameplay",
        question: "玩家最常做的动作是什么？",
    },
    SlotPrompt {
        slot: "win_condition",
        question: "做到什么，就算成功或过关？",
    },
    SlotPrompt {
        slot: "control_method",
        question: "孩子要怎么控制主角？",
    },
    SlotPrompt {
        slot: "feedback",
        question: "打中、得分或过关时，要看到什么反馈？",
    },
];

const GAME_LEARNING_HINTS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "main_character",
        question: "知道主角是谁，程序才知道谁在移动、攻击和冒险。",
    },
    SlotPrompt {
        slot: "core_gameplay",
        question: "核心动作就像游戏的心跳，决定玩家每一秒在做什么。",
    },
    SlotPrompt {
        slot: "win_condition",
        question: "胜利条件能告诉程序什么时候说“你成功了”。",
    },
    SlotPrompt {
        slot: "control_method",
        question: "操作方式会决定孩子怎么把自己的想法变成动作。",
    },
    SlotPrompt {
        slot: "feedback",
        question: "反馈能让孩子知道刚才那一下有没有真的发生。",
    },
];

const WEB_UI_FOLLOW_UPS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "target",
        question: "你想先做哪个按钮、文字或小东西？",
    },
    SlotPrompt {
        slot: "trigger",
        question: "什么时候触发这个效果？",
    },
    SlotPrompt {
        slot: "visual_change",
        question: "触发以后，你想看到什么变化？",
    },
    SlotPrompt {
        slot: "feedback",
        question: "做成功以后，要给孩子看到什么提示？",
    },
];

const WEB_UI_LEARNING_HINTS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "target",
        question: "先定目标元素，程序才知道要改谁。",
    },
    SlotPrompt {
        slot: "trigger",
        question: "触发方式就是告诉程序“什么时候开始反应”。",
    },
    SlotPrompt {
        slot: "visual_change",
        question: "变化效果能让孩子一眼看到操作真的生效了。",
    },
    SlotPrompt {
        slot: "feedback",
        question: "反馈会让页面不像卡住，而是像在回应你。",
    },
];

const CODE_EXPLAIN_FOLLOW_UPS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "code_goal",
        question: "你想先听它在做什么，还是先听最重要的一行？",
    },
    SlotPrompt {
        slot: "important_part",
        question: "你最看不懂的是哪一小段？",
    },
];

const CODE_EXPLAIN_LEARNING_HINTS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "code_goal",
        question: "先知道你想懂哪一部分，解释才不会一下子讲太多。",
    },
    SlotPrompt {
        slot: "important_part",
        question: "找出最卡住的一小段，就能把大代码拆成小问题。",
    },
];

const AI_FEATURE_FOLLOW_UPS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "input_type",
        question: "它要听声音、看图片，还是读文字？",
    },
    SlotPrompt {
        slot: "output_type",
        question: "它判断完以后，要怎么回应你？",
    },
    SlotPrompt {
        slot: "feedback",
        question: "处理中和完成时，要让孩子看到什么提示？",
    },
];

const AI_FEATURE_LEARNING_HINTS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "input_type",
        question: "AI 要先知道自己看什么或听什么，后面才有东西可以判断。",
    },
    SlotPrompt {
        slot: "output_type",
        question: "输出方式会决定 AI 最后怎么把结果告诉孩子。",
    },
    SlotPrompt {
        slot: "feedback",
        question: "处理中提示能让孩子知道 AI 还在认真想，不是坏掉了。",
    },
];

const GENERIC_FOLLOW_UPS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "goal",
        question: "你最想先做出来的是什么？可以随便说一句。",
    },
    SlotPrompt {
        slot: "core_behavior",
        question: "它最重要的动作或功能是什么？",
    },
];

const GENERIC_LEARNING_HINTS: &[SlotPrompt] = &[
    SlotPrompt {
        slot: "goal",
        question: "先定目标，程序才知道第一步要往哪里走。",
    },
    SlotPrompt {
        slot: "core_behavior",
        question: "知道最重要的动作，AI 才不会只做一个空壳。",
    },
];

const GAME_DESIGN: SkillSpec = SkillSpec {
    id: "game_design",
    title_prefix: "游戏需求",
    required_slots: &["goal", "main_character", "core_gameplay", "win_condition"],
    follow_up_questions: GAME_FOLLOW_UPS,
    learning_hints: GAME_LEARNING_HINTS,
    technical_suggestion: "优先用 HTML Canvas 或 React + Canvas 实现 2D 可玩原型；需要物理效果时可用简单碰撞检测；暂不引入复杂游戏引擎，除非需求明确需要。",
    implementation_steps: "1. 建立游戏状态：开始、进行中、胜利、失败/重来。\n2. 搭建画面：背景、主角、敌人/目标物、分数或进度提示。\n3. 实现核心操作：移动、攻击、收集、碰撞或躲避。\n4. 实现核心规则：如何得分、如何受伤、如何过关、何时升级。\n5. 加入儿童可理解反馈：短文字、颜色变化、音效占位或动画反馈。\n6. 提供一个可直接运行的入口和简单使用说明。",
    acceptance_criteria: "- 孩子能在 30 秒内开始玩到核心玩法。\n- 主角、敌人/目标、操作方式和胜利条件都能在界面上看出来。\n- 至少有一种明确反馈：得分、升级、过关、受伤或重新开始。\n- 面向孩子的说明不超过 3 句，且不用复杂术语。\n- 没有明显卡死、空白画面或无法重来的情况。",
    depth_guidance: "- 不只写“做一个游戏”，要把玩法循环写清楚：孩子做什么、系统怎么反馈、怎样算成功。\n- 如果孩子提到角色、武器、敌人、金币、boss、过关、升级，要全部保留进需求。\n- 缺少关卡、数值、难度时，用温和默认值，不要打断孩子继续追问过多。",
    child_output_guidelines: "- 界面文字像游戏提示，不像教材；例如“打败怪兽就过关”。\n- 如果需要解释技术，只轻轻带一句，比如“这里用碰撞检测判断有没有打中”。\n- 反馈要即时：打中、受伤、升级、胜利都要看得见。",
    default_assumptions: "- 采用轻量 2D 原型，先保证核心玩法能跑通。\n- 难度默认偏低，让孩子第一次就能完成一次成功体验。",
};

const WEB_UI: SkillSpec = SkillSpec {
    id: "web_ui",
    title_prefix: "网页交互需求",
    required_slots: &["goal", "target", "trigger", "visual_change"],
    follow_up_questions: WEB_UI_FOLLOW_UPS,
    learning_hints: WEB_UI_LEARNING_HINTS,
    technical_suggestion: "优先用 React + CSS 实现清晰交互，状态变化要即时可见；动画用 CSS transition 或 requestAnimationFrame，避免过重依赖。",
    implementation_steps: "1. 搭建页面结构和目标元素。\n2. 实现触发动作和视觉变化。\n3. 加入清楚的状态反馈，如成功、处理中、错误或重置。\n4. 保证文字、按钮和输入区高对比可读。\n5. 检查桌面和移动宽度下不遮挡。",
    acceptance_criteria: "- 用户触发后能看到明确变化。\n- 按钮、输入、状态文字清楚可见。\n- 页面在桌面和移动宽度下不遮挡。\n- 面向孩子的提示短、具体、可执行。",
    depth_guidance: "- 不只写“做一个按钮/页面”，要写清触发前、触发时、触发后的状态。\n- 保留孩子说过的颜色、动画、元素名称和交互意图。",
    child_output_guidelines: "- 提示语要短，按钮文字要直白。\n- 颜色和动画用于帮助孩子理解发生了什么，不要只做装饰。",
    default_assumptions: "- 默认优先做桌面和普通浏览器可用的交互。\n- 视觉风格默认清晰、高对比、适合儿童理解。",
};

const CODE_EXPLAIN: SkillSpec = SkillSpec {
    id: "code_explain",
    title_prefix: "代码解释需求",
    required_slots: &["code_goal"],
    follow_up_questions: CODE_EXPLAIN_FOLLOW_UPS,
    learning_hints: CODE_EXPLAIN_LEARNING_HINTS,
    technical_suggestion: "先解释代码意图，再解释关键变量/函数，最后给一个孩子可以安全尝试的小改动；不要变成完整语法课。",
    implementation_steps: "1. 用一句话概括代码在做什么。\n2. 找出 1 到 3 个最关键的变量、函数或流程。\n3. 用生活类比解释运行过程。\n4. 给一个孩子能尝试的小改动，并说明会看到什么变化。",
    acceptance_criteria: "- 解释不超过三段，每段短句。\n- 指出代码的关键部分。\n- 给出一个孩子可以尝试的修改点。\n- 不要求孩子先理解完整专业术语。",
    depth_guidance: "- 不只翻译代码，要说明它解决什么问题、关键步骤是什么、孩子改哪里能看到变化。",
    child_output_guidelines: "- 用孩子能懂的话讲，不要先抛术语。\n- 可以保留技术名，但必须配一句简单解释。",
    default_assumptions: "- 默认用小学高年级也能理解的语言解释。\n- 默认只挑最关键的 1 到 3 个代码点讲清楚。",
};

const AI_FEATURE: SkillSpec = SkillSpec {
    id: "ai_feature",
    title_prefix: "AI 功能需求",
    required_slots: &["goal", "input_type", "output_type"],
    follow_up_questions: AI_FEATURE_FOLLOW_UPS,
    learning_hints: AI_FEATURE_LEARNING_HINTS,
    technical_suggestion: "先做规则或 mock 版本验证交互，再接入真实模型/API；明确输入、处理中、输出和失败兜底。",
    implementation_steps: "1. 明确输入内容和触发方式。\n2. 明确 AI 要判断、生成或分类的结果。\n3. 先做 mock/规则版，保证交互闭环跑通。\n4. 接入真实模型/API，并加入 loading、失败提示和重试。\n5. 用短句解释 AI 正在做哪一步。",
    acceptance_criteria: "- 输入、处理中、输出三个状态清楚。\n- API 失败时有友好提示和重试办法。\n- 不让用户误以为系统卡住。\n- 面向孩子解释时只讲“它正在看/听/判断什么”。",
    depth_guidance: "- 不只写“接 AI”，要写清输入、模型/规则要判断什么、输出给孩子看的是什么、失败时怎么办。",
    child_output_guidelines: "- 让孩子知道 AI 正在“听/看/判断/回答”，不要显示复杂模型细节。\n- 失败时说“我没听清，再试一次”，不要显示原始错误。",
    default_assumptions: "- 默认先做 mock 或规则版本验证体验，再预留真实模型接口。\n- 默认所有处理中状态都要可见，避免孩子以为卡住。",
};

const GENERIC: SkillSpec = SkillSpec {
    id: "generic",
    title_prefix: "编程需求",
    required_slots: &["goal", "core_behavior"],
    follow_up_questions: GENERIC_FOLLOW_UPS,
    learning_hints: GENERIC_LEARNING_HINTS,
    technical_suggestion: "优先做一个最小可运行版本，但 prompt 必须写清目标、交互、状态、验收和默认假设。",
    implementation_steps: "1. 搭建最小可运行版本。\n2. 实现核心行为和反馈。\n3. 加入错误/空状态处理。\n4. 验证用户能完成目标。\n5. 给出下一步可扩展建议。",
    acceptance_criteria: "- 能完成孩子描述的核心目标。\n- 有清楚的成功反馈。\n- 输出内容对孩子短，对执行 AI 足够完整。\n- 不输出无关长文。",
    depth_guidance: "- 把孩子的原始意图转换成明确任务，同时保留所有已经说出的细节。",
    child_output_guidelines: "- 面向孩子的文字短、具体、可操作；面向执行 AI 的 prompt 完整、专业、可实现。",
    default_assumptions: "- 默认先做最小可运行版本，再补扩展能力。",
};

pub fn get_skill(id: &str) -> &'static SkillSpec {
    match id {
        "game_design" => &GAME_DESIGN,
        "web_ui" => &WEB_UI,
        "code_explain" => &CODE_EXPLAIN,
        "ai_feature" => &AI_FEATURE,
        _ => &GENERIC,
    }
}

pub fn skill_id_for_route(route_kind: &str) -> &'static str {
    match route_kind {
        "game_idea" | "game_rule" => "game_design",
        "web_ui" => "web_ui",
        "code_explain" => "code_explain",
        "ai_feature" => "ai_feature",
        _ => "generic",
    }
}
