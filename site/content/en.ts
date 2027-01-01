import type { Content } from './types'

// Every word on the site in English. ar.ts has the same shape; README.md says how to add a feature.

const en: Content = {
  lang: 'en',
  dir: 'ltr',
  meta: {
    title: 'Pebble: a living, notch-style island for Windows',
    description: 'A free, open-source notch-style island for Windows 10 and 11, with Pip inside: music and synced lyrics, weather, notes, a quick bar, and your AI coding agents (Claude Code, Codex, Gemini CLI, Cursor and more), answered from the top of your screen.'
  },
  nav: { skip: 'Skip to content', features: 'Features', how: 'Get started', faq: 'FAQ', github: 'GitHub', language: 'Language', menu: 'Sections' },
  hero: {
    eyebrow: 'Free and open source for Windows',
    title: 'A living island for Windows',
    lead: 'Your music, lyrics, weather, notes and AI agents, at the top of your screen.',
    rotate: { before: 'Your', words: ['music', 'lyrics', 'weather', 'notes', 'AI agents'], after: 'at the top of your screen.' },
    download: 'Download for Windows',
    downloadSub: 'Latest release',
    store: 'Get it from Microsoft Store',
    native: { label: 'Try Pebble Native', tag: 'Rust beta', sub: '3× lighter, starts twice as fast', store: 'Microsoft Store', soon: 'Coming soon' },
    small: 'Free · Open source (MIT) · Windows 10 and 11',
    worksWith: 'Follows',
    agents: ['Claude Code', 'Codex', 'Gemini CLI', 'Cursor', 'OpenCode', 'Aider', 'DeepSeek Harness', 'Any MCP agent'],
    news: { badge: 'New in 0.9', text: 'Pip is a glass pearl now', to: 'pip' }
  },
  demo: {
    label: 'A live demo of the Pebble island playing music and following an agent',
    hint: 'Try it: answer from the island',
    agent: 'Claude Code',
    project: 'webshop',
    time: '08:27',
    working: 'Edit cart.js',
    asks: 'webshop asks',
    question: 'Allow Bash: npm test?',
    allow: 'Allow',
    deny: 'Deny',
    done: 'Done · tests pass',
    denied: 'Stopped · you said no',
    music: { song: 'Paper Birds', artist: 'Lo-fi mix' },
    terminal: {
      title: 'Terminal · webshop',
      prompt: 'fix the cart total when a coupon is used',
      working: ['Read cart.js', 'Grep "total"', 'Edit cart.js'],
      ask: 'Waiting for permission: Bash(npm test)',
      done: ['Bash(npm test): 12 passed', 'The coupon now applies to the total.'],
      denied: 'Permission denied from Pebble'
    }
  },
  statuses: { ready: 'Ready', working: 'Working', done: 'Done', stopped: 'Stopped', needs: 'Needs you' },
  story: {
    kicker: 'How the island feels',
    title: 'Quiet when nothing happens. Lit when it matters.',
    steps: [
      { state: 'resting', title: 'Resting', text: 'A small pill with Pip in it. At rest it draws no frames at all, so it costs your PC next to nothing.' },
      { state: 'working', title: 'Working', text: 'An agent starts: Pip lights the island blue and a light runs round its edge, with the project and the step it is on.' },
      { state: 'ask', title: 'Needs you', text: 'It wants permission, asks a question or has a plan: the island turns amber and grows into a card. Answer with one click, even when it was tucked away.' },
      { state: 'done', title: 'Done', text: 'The task is finished and the island turns green. Pip is happy for a few seconds, then the island settles by itself. Open it, and the result is still there.' }
    ]
  },
  box: {
    kicker: "Pip's page",
    title: 'One box for everything',
    lead: "Ctrl+Alt+K opens Pip's page with the box ready. Ask in plain words, in any of its nine languages: the answer shows above the box as you type, and Enter takes it. Anything else goes to Pip.",
    points: [
      "Sums, units, and currencies at the European Central Bank's daily rates",
      'The time anywhere, or 9am London in New York',
      'Timers the island counts down',
      'Colours, translations, and tools for what you copied',
      'Tab asks Pip, even when there is an instant answer'
    ],
    label: "A live demo of the box on Pip's page",
    placeholder: 'Message Pip…',
    try: "Click in and type your own: it answers with the app's own code.",
    enter: 'Enter copies',
    starts: 'Enter starts it',
    into: 'into {lang}',
    timer: 'Timer',
    canned: 'In the app, Pip translates it as you type.',
    pipAnswers: 'In the app, Pip answers this one.',
    toPip: 'In the app, Enter sends this to Pip.',
    appOnly: 'This one works in the app: it reads your screen, what you copied or your running timers.',
    rates: "Getting today's exchange rates…",
    noRates: 'The rates did not load here. In the app they come from the European Central Bank.',
    examples: [
      { q: "what's 15% of 80" },
      { q: 'how many miles is 5 km' },
      { q: 'what time is it in Tokyo' },
      { q: '#53e4ff' },
      { q: 'set a timer for 10 minutes for tea' },
      { q: 'translate good morning to French', a: 'Bonjour' }
    ]
  },
  featuresTitle: {
    kicker: 'Everything in the island',
    title: 'Made for agents. Handy all day.',
    lead: 'The open island has its pages on top: Home, Agents, Pip, Music, Files, Clipboard, Notes, Focus and Widgets. Keep the ones you use.'
  },
  features: [
    {
      id: 'agents',
      icon: 'agents',
      kicker: 'Follow agents live',
      title: 'Every agent, one glance',
      text: 'Pebble connects the agents it finds on your PC and shows what each one does: the prompt, every step, the diff, the answer. Several sessions sit side by side as tabs.',
      points: ['Claude Code, Codex, Gemini CLI, Cursor, OpenCode, Aider and DeepSeek Harness', 'Any agent that speaks MCP can message you and ask', 'Status is a shape as well as a colour', 'Jump to terminal brings the right window forward', 'Claude Code background sessions too (claude --bg), opened in a terminal with one click'],
      shots: [{ src: 'open', alt: 'The open island on the Agents page: a session working, its steps and a diff of cart.js', h: 312 }],
      live: 'status',
      mood: 'focused'
    },
    {
      id: 'answer',
      icon: 'answer',
      kicker: 'Answer from the island',
      title: 'Allow, answer, approve. Without switching windows.',
      text: 'When Claude Code wants permission, asks a question or has a plan for you, the island grows into a card. Pick an answer, type your own, or send the plan back with feedback, or answer from the keyboard without leaving your app. After it stops, reply and it carries on.',
      points: ['Allow, Always allow or Deny', 'Ctrl+Alt+Y allows and Ctrl+Alt+N denies, from any app', 'Questions with options, or your own answer', 'Approve a plan, or send it back with feedback', 'Clicks are ignored for the first 0.6 s, so you never answer by accident'],
      shots: [
        { src: 'question', alt: 'A question card on the island with four answer buttons', h: 164 },
        { src: 'plan', alt: 'A plan to review on the open island, with Approve and Send back', h: 436 }
      ],
      mood: 'alert'
    },
    {
      id: 'usage',
      icon: 'gauge',
      kicker: 'Usage forecast',
      title: 'See the limit coming',
      text: 'Your Claude session and weekly limits come straight from Anthropic with the sign-in Claude Code keeps on your PC, so they show for the Claude app too. Codex and DeepSeek Harness usage is there as well. Each limit also shows where it is heading at the pace you are working.',
      points: ['"At this pace, full at 16:10", under each limit', 'A warning at 75%, 90% and 100%, once each', 'A notice when a nearly full limit starts over', 'A usage ring on the island'],
      shots: [{ src: 'page-usage', alt: 'The Usage tab: each limit with a bar, where it is heading at this pace and when it resets', h: 372 }],
      live: 'usage',
      chips: [
        { id: '75', label: '75%', sub: 'Heads up' },
        { id: '90', label: '90%', sub: 'Almost there' },
        { id: '100', label: '100%', sub: 'Limit reached' }
      ],
      mood: 'alert'
    },
    {
      id: 'week',
      icon: 'chart',
      kicker: 'Your week',
      title: 'Seven days, at a glance',
      text: 'History opens with the last seven days: a bar for each day, and the part each agent had in it. Look at it by tasks, by time or by cost.',
      points: ['Tasks, time and cost, for each agent', 'Point at a day to see just that day', 'Cost is Claude Code\'s own estimate at list prices, not your bill', 'Kept on your PC'],
      live: 'week',
      chips: [
        { id: 'tasks', label: 'Tasks', sub: '41' },
        { id: 'time', label: 'Time', sub: '9 h 40 m' },
        { id: 'cost', label: 'Cost', sub: '$26.80' },
        { id: 'title', label: 'Last 7 days' },
        { id: 'days', label: 'Thu Fri Sat Sun Mon Tue Wed' }
      ],
      mood: 'happy'
    },
    {
      id: 'languages',
      icon: 'globe',
      kicker: 'Nine languages',
      title: 'Speaks your language',
      text: 'The island, Settings, the welcome tour, the tray and notifications, in nine languages. Pip\'s box understands sums, timers and times in each of them, and writes numbers and dates its way.',
      points: ['A new install starts in Windows\' own language', 'Arabic runs right to left, code and the player do not', 'Adding a language is one file and one line of code'],
      live: 'lang',
      mood: 'happy'
    },
    {
      id: 'pip',
      icon: 'pip',
      kicker: 'New in 0.9 · Meet Pip',
      title: 'A tiny companion with a big heart',
      text: 'Pip is a glass pearl, and the island\'s edge swells round him to make his seat. He glows in the colour of what your agent does, and he feels it: focused while it works, happy when it is done, curious when you point at him. He dances to your music and falls asleep when you are away.',
      points: ['Moods for every moment, plus a blink and a wink', 'Outfits earned by finished tasks: glasses, cap, headphones, crown', 'Seasonal hats by themselves, or your own SVG outfit', 'Poke him a few times. He has opinions.', 'Miss the robot he was? One switch brings him back'],
      shots: [{ src: 'pip-gallery', alt: 'Pip in every mood and outfit', size: [720, 360] }],
      live: 'pip',
      chips: [
        { id: 'idle', label: 'Idle' },
        { id: 'curious', label: 'Curious' },
        { id: 'focused', label: 'Focused' },
        { id: 'happy', label: 'Happy' },
        { id: 'love', label: 'Love' },
        { id: 'dancing', label: 'Dancing' },
        { id: 'sleepy', label: 'Sleepy' },
        { id: 'alert', label: 'Asks you' }
      ],
      mood: 'happy'
    },
    {
      id: 'home',
      icon: 'home',
      kicker: 'Home',
      title: 'Your day at a glance',
      text: 'A big clock, picture tiles for weather, music, agents and focus, and your whole day on one line: meetings, tasks and the next prayer. Under it, your to-dos, your devices\' batteries and today with your agents.',
      points: ['Click the weather for the forecast in your city', 'Volume, mute, microphone and power mode', 'Point at the resting island for the time and weather'],
      shots: [{ src: 'page-home', alt: 'The Home page: a big clock, tiles for weather, music, an agent and focus, the day on one line, and batteries', h: 390 }],
      mood: 'idle'
    },
    {
      id: 'music',
      icon: 'music',
      kicker: 'Music',
      title: 'Whatever plays, at your fingertips',
      text: 'Spotify, a browser tab or any player: Pebble reads Windows\' media controls. The cover lights the whole page and leans towards your mouse, and the lyrics light up word by word. The resting island shows the line being sung and a real sound wave.',
      points: ['Player | Lyrics, timed from LRCLIB', 'Each app\'s own volume and mute, like a mixer', 'Pip dances while music plays'],
      shots: [
        { src: 'page-music', alt: 'The Music page with the cover, controls and lyrics', h: 284 },
        { src: 'music', alt: 'The resting island with the album cover and a sound wave', h: 62 }
      ],
      mood: 'dancing'
    },
    {
      id: 'files',
      icon: 'folder',
      kicker: 'Files',
      title: 'A shelf at the top of your screen',
      text: 'Drop files on the island to keep them handy, then drag them out into any app. Snip part of the screen: the picture lands on the shelf and its text goes to your clipboard list.',
      points: ['Drag in, drag out', 'Snip with the text read for you', 'Phone drop: scan a QR code to send files both ways on your Wi-Fi'],
      shots: [
        { src: 'page-files', alt: 'The Files page with three files on the shelf and the Snip and Phone tools', h: 258 },
        { src: 'page-phone', alt: 'The Phone page with a QR code to scan', h: 280 }
      ],
      mood: 'curious'
    },
    {
      id: 'clipboard',
      icon: 'clipboard',
      kicker: 'Clipboard',
      title: 'Everything you copied, nothing you leaked',
      text: 'Your last 25 copied texts and pictures, kept in memory only and never on disk. Pin the ones you need again.',
      points: ['Pictures too', 'Pins stay at the top and survive Clear', 'Copies marked private by password managers are skipped', 'Keys and tokens show only their ends'],
      shots: [{ src: 'page-clipboard', alt: 'The Clipboard page with three copied entries, each with pin and remove', h: 222 }],
      mood: 'idle'
    },
    {
      id: 'notes',
      icon: 'notes',
      kicker: 'Notes & To-do',
      title: 'Write it down before it slips',
      text: 'Notes are saved as you type. Tasks can have a time: the island reminds you (Done, or In 10 min) and so does Windows. Some things repeat daily.',
      points: ['Saved as you type', 'Reminders on the island', 'Daily repeats'],
      shots: [{ src: 'page-notes', alt: 'The Notes page with a list of notes and one open', h: 350 }],
      mood: 'curious'
    },
    {
      id: 'focus',
      icon: 'timer',
      kicker: 'Focus',
      title: 'Deep work, gently kept',
      text: 'Start a timer and its 60 marks go out one by one, with a ring around Pip on the island and a chime at the end. Rain, deep or waves play while it runs. Then another round, or a short break.',
      points: ['Focus sounds: rain, deep, waves', 'A stone on the pile for every finished round', 'Focus guard: a calm screen asks you to breathe before a distracting site or app'],
      shots: [
        { src: 'page-focus', alt: 'The Focus page: a ring of 60 marks around the time, and a stone for each round', h: 278 },
        { src: 'focus', alt: 'The resting island with the focus ring around Pip', h: 62 }
      ],
      mood: 'focused'
    },
    {
      id: 'day',
      icon: 'sun',
      kicker: 'Your day',
      title: 'Water, a stretch, a prayer, a pause',
      text: 'Reminders to drink water and stand up, only within your hours, and time away counts as a break. Prayer times are worked out on your PC from your city. Screen time shows your top apps today, counted on this PC only.',
      points: ['Water and stand-up reminders', 'Prayer times, a reminder at each, music can pause', 'Screen time, today only, never sent anywhere'],
      live: 'peeks',
      chips: [
        { id: 'water', label: 'Drink water', sub: 'Pip reminds you' },
        { id: 'stand', label: 'Stand up', sub: 'A short stretch' },
        { id: 'prayer', label: 'Prayer times', sub: 'The next one on Home' },
        { id: 'screen', label: 'Screen time', sub: 'Your top app today' }
      ],
      mood: 'happy'
    },
    {
      id: 'connectors',
      icon: 'plug',
      kicker: 'Connectors',
      title: 'Your world, in the island',
      text: 'Connectors bring apps and web services in: a chip next to Pip, cards on Home and Widgets, live activities and notifications. Write your own in a few lines.',
      points: ['GitHub: reviews waiting and your CI live on the island. Approve, merge or run failed checks again from the card', 'Local servers: which dev servers answer on this PC. Open or stop one, with a notice when one goes down', 'Countdowns: the days until the dates you care about', 'Watch a value: price alerts, only when it goes above or below your limits', 'Weather, news feeds, live scores, a calendar with a Join button', 'Webhook inbox and DeepSeek balance; each one runs with only what it declares'],
      shots: [
        { src: 'page-actions', alt: 'The Widgets page: pull requests with Approve and Merge buttons, and local servers with Stop buttons', h: 372 },
        { src: 'page-widgets', alt: 'The Widgets page with connector cards', h: 372 }
      ],
      mood: 'curious'
    },
    {
      id: 'pip-acts',
      icon: 'sparkle',
      kicker: 'Pip can do things',
      title: 'Say it, and Pip does it',
      text: 'Ask for a timer, a reminder, a note, quieter music or a focus round. Pip does it and shows what he did under his answer.',
      points: ['Undo for what he added', 'He asks before he stops or finishes anything; no answer means no', 'Works with Claude Code or your own Anthropic key'],
      live: 'acts',
      chips: [
        { id: 'you', label: 'Remind me to call Sam at 5, and pause the music' },
        { id: 'pip', label: 'I set the reminder and paused the music.' },
        { id: 'reminder', label: 'Reminder: call Sam, 5:00 PM' },
        { id: 'music', label: 'Music paused' },
        { id: 'you2', label: 'Stop the pasta timer' },
        { id: 'ask', label: 'Stop the timer: pasta' },
        { id: 'stopped', label: 'Timer stopped: pasta' },
        { id: 'kept', label: 'The timer keeps running' },
        { id: 'undo', label: 'Undo' },
        { id: 'undone', label: 'undone' },
        { id: 'yes', label: 'Do it' },
        { id: 'no', label: 'Not now' }
      ],
      mood: 'happy'
    },
    {
      id: 'chat',
      icon: 'chat',
      kicker: 'Pip\'s chat',
      title: 'Ask Pip. Show him a window.',
      text: 'Type or talk to him on his page. Point at a window and Pip sees it: its picture and the text on it go with your next message. In Word, he proposes fixes as tracked changes you accept or reject.',
      points: ['Show him a window: Ctrl+Alt+B', 'Talk to him: Ctrl+Alt+Space. It sends when you stop talking', 'Fix in Word, as tracked changes'],
      live: 'chat',
      chips: [
        { id: 'you', label: 'What does this error mean?' },
        { id: 'pip', label: 'The import path is wrong: cart.js lives in src/.' },
        { id: 'you', label: 'Fix my letter in Word' },
        { id: 'pip', label: '3 fixes ready as tracked changes.' }
      ],
      mood: 'love'
    },
    {
      id: 'free-ai',
      icon: 'sparkle',
      kicker: 'A free AI out of the box',
      title: 'Pip answers from the first minute',
      text: 'A new Pebble answers right away with a free AI: Pollinations, an open model, with no account and no key. Your own Claude Code, Codex or an API key is one click away in Settings, and the note there says plainly where your messages go.',
      points: ['No account, no key, no setup', 'Switch to Claude Code, Codex or your own API key anytime', 'API keys are kept encrypted and go only to that provider', 'Already using Pebble? Nothing changes: you keep Claude Code'],
      live: 'ai',
      chips: [
        { id: 'free', label: 'Free AI', sub: 'Pollinations · no account or key' },
        { id: 'claude', label: 'Claude Code', sub: 'Your own plan' },
        { id: 'codex', label: 'Codex', sub: 'Your ChatGPT login' },
        { id: 'api', label: 'Your API key', sub: 'Anthropic, OpenAI, Gemini or DeepSeek' }
      ],
      mood: 'happy'
    },
    {
      id: 'voices',
      icon: 'speaker',
      kicker: 'Natural voices',
      title: 'Pip reads aloud, in 50+ languages',
      text: "The speaker on an answer reads it in its own language, with a natural voice that runs on your PC (Piper). They are an optional download: choose Natural in Settings and the engine comes once (22 MB), then a language's voice (about 60 MB) the first time an answer in it is read. Nothing you read is sent anywhere.",
      points: ['Each answer in the voice of its own language', 'Optional: nothing downloads until you choose them', "Windows' own voices read until then, with nothing to download"],
      live: 'voices',
      chips: [
        { id: 'en', label: 'English', sub: "Hi, I'm Pip. I live at the top of your screen." },
        { id: 'ar', label: 'Arabic', sub: 'مرحبا، أنا بيب. أعيش في أعلى شاشتك.' },
        { id: 'fr', label: 'French', sub: "Salut, je suis Pip. J'habite en haut de ton écran." },
        { id: 'es', label: 'Spanish', sub: 'Hola, soy Pip. Vivo en la parte de arriba de tu pantalla.' },
        { id: 'de', label: 'German', sub: 'Hallo, ich bin Pip. Ich wohne oben auf deinem Bildschirm.' }
      ],
      mood: 'dancing'
    },
    {
      id: 'batteries',
      icon: 'plug',
      kicker: 'Accessory batteries',
      title: 'Know before your mouse dies',
      text: "Home shows your wireless mouse, keyboard, headphones and controllers with their batteries. When one connects, the island peeks with its name and battery; when one runs low, it tells you at 20%, and with a notification at 10%.",
      points: ['Bluetooth devices of any brand', 'Xbox and other game controllers', 'Razer and Logitech wireless receivers', 'A peek when one connects or runs low'],
      live: 'batteries',
      chips: [
        { id: 'mouse', label: 'Razer Viper V3 HyperSpeed', sub: '69' },
        { id: 'controller', label: 'Xbox Wireless Controller', sub: '34' },
        { id: 'headset', label: 'Nothing Ear (a)', sub: '90' },
        { id: 'connected', label: 'Headphones connected' },
        { id: 'low', label: 'Battery low: charge it soon' }
      ],
      mood: 'happy'
    },
    {
      id: 'game-strip',
      icon: 'gamepad',
      kicker: 'Game strip',
      title: "Your PC's readings, over the game",
      text: 'In a full-screen game or video the island steps aside and a thin strip stays on top: CPU and GPU use and temperatures, memory, the time, your agents and the song. Ctrl+Alt+G shows or hides it, and Settings → Game strip picks its items and their order.',
      points: ['Stays over full-screen games and videos', 'GPU use and temperature as Task Manager reads them', 'Ctrl+Alt+G turns it on or off', 'Your items, in your order'],
      live: 'strip',
      chips: [
        { id: 'cpu', label: 'CPU', sub: '%' },
        { id: 'cpuTemp', label: 'CPU', sub: '°C' },
        { id: 'ram', label: 'RAM', sub: '%' },
        { id: 'gpu', label: 'GPU', sub: '%' },
        { id: 'gpuTemp', label: 'GPU', sub: '°C' }
      ],
      mood: 'focused'
    },
    {
      id: 'peeks',
      icon: 'peek',
      kicker: 'Peeks',
      title: 'Little notices, right where you look',
      text: 'When something changes, the island peeks out for a moment and settles again. Point at one and it stays put, so its buttons are easy to hit.',
      points: ['Sound device, Caps Lock, keyboard language', 'Microphone, charger, network', 'Usage warnings and updates'],
      live: 'peeks',
      chips: [
        { id: 'sound', label: 'Sound', sub: 'Sound plays here now' },
        { id: 'caps', label: 'Caps Lock', sub: 'On' },
        { id: 'mic', label: 'Microphone', sub: 'Muted for every app' },
        { id: 'charge', label: 'Charging', sub: 'Charger connected' }
      ],
      mood: 'curious'
    },
    {
      id: 'look',
      icon: 'palette',
      kicker: 'Make it yours',
      title: 'Your colours, your corner',
      text: 'Six themes and Auto, which follows Windows\' light or dark mode. Customize colours with a live preview. Put the island left, middle or right, as a notch or a floating pill, detailed or minimal.',
      points: ['Themes and your own colours', 'Left, middle or right along the top', 'Minimal island', 'Game mode hides it; the game strip shows your PC\'s readings', 'Living skins: embers, frost, a web at night'],
      live: 'themes',
      chips: [
        { id: 'default', label: 'Default' },
        { id: 'midnight', label: 'Midnight' },
        { id: 'graphite', label: 'Graphite' },
        { id: 'black', label: 'Black' },
        { id: 'mist', label: 'Mist (light)' },
        { id: 'high-contrast', label: 'High contrast' }
      ],
      mood: 'love'
    },
    {
      id: 'access',
      icon: 'keyboard',
      kicker: 'For everyone',
      title: 'Keyboard first, screen readers welcome',
      text: 'Ctrl+Alt+P hands the island the keyboard: Tab and Enter answer, arrows move between pages, Esc gives the keyboard back to your app. Screen readers hear what finished, stopped or needs you.',
      points: ['Status as a shape, not only a colour', 'Windows contrast themes', 'Motion follows Windows\' animation setting'],
      live: 'keys',
      chips: [
        { id: 'open', label: 'Ctrl+Alt+P', sub: 'Open with the keyboard' },
        { id: 'answer', label: 'Tab · Enter', sub: 'Answer' },
        { id: 'allow', label: 'Ctrl+Alt+Y', sub: 'Allow, from any app' },
        { id: 'deny', label: 'Ctrl+Alt+N', sub: 'Deny, from any app' },
        { id: 'pages', label: '← →', sub: 'Between pages' },
        { id: 'close', label: 'Esc', sub: 'Back to your app' },
        { id: 'tuck', label: 'Ctrl+Alt+H', sub: 'Tuck away' }
      ],
      mood: 'idle'
    },
    {
      id: 'rest',
      icon: 'leaf',
      kicker: 'Always on, kept light',
      title: 'Rests when you do',
      text: 'Pebble runs all day, so it does as little as it can. At rest the island draws no frames. When you are away, in a full-screen game or have tucked it away, what nobody needs pauses, and it wakes within seconds when you are back.',
      points: ['About 14% of one CPU core while an agent works', 'Under 10% while music plays on the resting island', 'About 0.1% while tucked away', 'Connectors and readings rest on battery'],
      live: 'pip',
      mood: 'sleepy'
    },
    {
      id: 'privacy',
      icon: 'shield',
      kicker: 'Privacy',
      title: 'Your PC. Your data.',
      text: 'Pebble has no server of its own. It talks to the outside only for features you switch on, and only to that feature\'s service. API keys and connector secrets are encrypted for your Windows account.',
      points: ['No account', 'No analytics', 'No tracking', 'Data stays on your PC', 'Clipboard and chat stay in memory'],
      mood: 'love'
    }
  ],
  more: {
    kicker: 'And the little things',
    title: 'Small touches, all over',
    lead: 'The details that make it feel finished.',
    items: [
      { icon: 'timer', title: 'Timers on the island', text: '"set a timer for 10 minutes for tea" or "remind me in 5 min to stretch" in Pip\'s box: the island counts it down. Type "timer" to see the running ones and stop them.' },
      { icon: 'sparkle', title: 'Buttons that answer', text: 'A card\'s button spins while it works and ticks when it is done. Then its row folds away.' },
      { icon: 'bolt', title: 'Stays awake', text: 'Switch it on and your PC does not sleep while an agent works. Only when plugged in.' },
      { icon: 'disk', title: 'Disk almost full', text: 'A warning when the Windows drive is almost full.' },
      { icon: 'chat', title: 'Explain what you copied', text: '"explain this" or "summarize this" in Pip\'s box sends what you copied to Pip, only when you press Enter.' },
      { icon: 'terminal', title: 'Long commands', text: 'PowerShell or Git Bash tell you when a command of 10 s or more finishes, red when it failed.' },
      { icon: 'code', title: 'VS Code and Cursor', text: 'The extension shows the exact terminal tab when you jump to it.' },
      { icon: 'prompt', title: 'The pebble command', text: 'pebble notify and pebble ask from any script or CI step.' },
      { icon: 'history', title: 'History', text: 'The last 40 finished turns, a click away.' },
      { icon: 'undo', title: 'Undo for 5 s', text: 'After clearing the clipboard or the shelf, or deleting a note.' },
      { icon: 'search', title: 'Settings search', text: 'Ctrl+F finds any setting and highlights it.' },
      { icon: 'sparkle', title: 'Suggested next step', text: 'Claude\'s next step shows on the island. A click answers it.' },
      { icon: 'line', title: 'Tucked away', text: 'A thin line: dashed when an agent stopped, dotted when one needs you.' },
      { icon: 'confetti', title: 'Confetti and hearts', text: 'After long tasks, and when you answer from the island.' },
      { icon: 'trophy', title: 'Achievements', text: 'Night owl, Quick one, Marathon and more.' },
      { icon: 'chip', title: 'Resting chips', text: 'Time, battery, CPU, memory or the next prayer beside Pip.' },
      { icon: 'gamepad', title: 'Game strip', text: 'Your PC\'s readings during a full-screen game.' },
      { icon: 'flame', title: 'Living skins', text: 'Embers when the CPU works hard, frost when it idles, vines after a long day.' },
      { icon: 'pip', title: 'App icon', text: 'Pip as a lavender, cream or graphite pearl.' },
      { icon: 'stethoscope', title: 'Diagnostics', text: 'Checks every part and gives you a report to copy.' },
      { icon: 'play', title: 'Test mode', text: 'Plays every state of the island without a real session.' },
      { icon: 'refresh', title: 'Updates itself', text: 'New versions arrive by themselves, with What\'s new, and install only once their signature checks out.' },
      { icon: 'hand', title: 'Welcome tour', text: 'Try opening, closing and tucking the real island, then name Pip.' },
      { icon: 'bell', title: 'Notifications by source', text: 'Needs you, done, connectors, focus: on or off each.' },
      { icon: 'backup', title: 'Careful with your files', text: 'Every config it touches gets a backup; uninstalling takes Pebble out again.' }
    ]
  },
  how: {
    kicker: 'Get started',
    title: 'Up and running in a minute',
    steps: [
      { title: 'Download and run', text: 'Get the installer for Windows 10 or 11. No admin rights needed. It is not code-signed yet, so Windows may ask once: More info, then Run anyway.' },
      { title: 'Pebble finds your agents', text: 'On start it connects every agent it finds on your PC. Restart sessions that were already running.' },
      { title: 'Work as usual', text: 'Point at the island, or press Ctrl+Alt+P. When an agent needs you, the island tells you, and you answer right there.' }
    ]
  },
  faq: {
    kicker: 'Questions',
    title: 'Good to know',
    items: [
      { q: 'Is Pebble free?', a: 'Yes. Pebble is free and open source under the MIT license. No account, no subscription.' },
      { q: 'Which agents does it work with?', a: 'Claude Code (also inside the Claude app), Codex, Gemini CLI, Cursor, OpenCode, Aider and DeepSeek Harness, plus any agent that speaks MCP. Claude Code\'s permissions, questions and plans are answered from the island; the others show what they do and tell you when they wait for you in their own window.' },
      { q: 'Do I need an AI account or key?', a: "No. Pip answers out of the box with a free AI (Pollinations, an open model; your messages go to pollinations.ai). Claude Code, Codex or your own Anthropic, OpenAI, Gemini or DeepSeek key is one click away in Settings → Pip's chat. If you already used Pebble, you keep Claude Code." },
      { q: 'How big is it?', a: 'The installer is about 119 MB. Natural voices are not in it: they download only if you choose them.' },
      { q: 'Will it slow my PC down?', a: 'Hardly. At rest the island draws no frames. While an agent works and the light runs round it, it uses about 14% of one CPU core; music on the resting island uses under 10%. When you are away or in a game, what nobody needs pauses.' },
      { q: 'What about my privacy?', a: 'Pebble has no server of its own: no account, no analytics, no tracking. It talks to a service only for a feature you switch on, such as lyrics, weather or the AI you pick for the chat. Keys are encrypted for your Windows account.' },
      { q: 'Why does Windows warn me about the installer?', a: 'The installer is not code-signed yet, so SmartScreen may show "Windows protected your PC" the first time. Choose More info, then Run anyway. The source code is all on GitHub.' },
      { q: 'Is there a Microsoft Store version?', a: 'Yes, as Pebble Pet. The Store installs it and keeps it up to date; the download from GitHub updates itself. Both get each new version.' },
      { q: 'Something went wrong. How do I tell you?', a: 'Settings → Advanced → Report a problem (also in the tray menu). Say what happened, add the diagnostics and the recent log if you like, and it opens a filled-in issue on GitHub for you to read and send. Your user folder is written as ~, and once posted, Pip’s free AI gives it a clear title.' },
      { q: 'What is Pebble Native?', a: 'Pebble rebuilt in Rust, without Electron: about a quarter of the memory, one process, and a small download. Almost all of Pebble is in it, but it is still a beta (over a third checked live so far) and comes from GitHub only. It installs next to Pebble; run one at a time. See Pebble Native above.' }
    ]
  },
  native: {
    kicker: 'Pebble Native',
    title: 'Pebble, rebuilt in native Rust',
    text: 'The same island, Pip and agents, without Electron: one small program written straight against Windows. Almost everything Pebble does is built in, the nine languages and the new look too, and it runs on a fraction of the memory and power. It is a beta: try it, tell us what breaks, and keep Pebble for your day.',
    badge: 'Beta',
    button: 'Download the beta',
    warningTitle: 'Before you try it',
    warning: [
      'It is a beta: over a third of it is checked live so far, so expect some rough edges.',
      'It comes from GitHub only, unsigned, so Windows may warn the first time (More info → Run anyway).',
      'It installs next to Pebble with its own settings. Run one of them at a time.'
    ],
    statsTitle: 'Lighter on your PC',
    statsNote: 'Measured on the same PC with fresh profiles, Pebble Native 0.9 against Pebble 0.7; the first window is from 0.7 and 0.5.3. Daily use takes Native a little higher, to about 90 MB or more. Lower is better.',
    legend: { native: 'Pebble Native', electron: 'Pebble' },
    stats: [
      { label: 'Memory', n: 77, e: 340, nl: '~77 MB', el: '310–365 MB' },
      { label: 'Processes', n: 1, e: 8, nl: '1', el: '8' },
      { label: 'First window', n: 0.6, e: 1.3, nl: '0.6 s', el: '1.3 s' },
      { label: 'CPU while agents work', n: 4, e: 14, nl: '~4%', el: '~14%' },
      { label: 'Download', n: 3.1, e: 119, nl: '3.1 MB', el: '119 MB' }
    ],
    compareTitle: 'Which one is for you',
    compareHead: ['', 'Pebble', 'Pebble Native'],
    compare: [
      ['Status', 'Stable, for every day', 'Beta'],
      ['Built with', 'Electron, with a small .NET helper', 'Rust and Windows itself, nothing in between'],
      ['Features', 'Everything', 'Almost all of Pebble; over a third checked live so far'],
      ['Motion', 'Smooth', 'Smooth, at about 4% of a core while an agent works'],
      ['Screen readers', 'Basic', 'The island and Settings read out with Narrator'],
      ['Languages', 'Nine, Arabic from right to left', 'The same nine'],
      ['Get it from', 'Microsoft Store, winget, GitHub', 'GitHub pre-releases'],
      ['Updates', 'By itself', 'By itself, from GitHub']
    ],
    missingTitle: 'Not there yet',
    missing: ['A Microsoft Store version, winget and code signing', 'Live checks of the rest: self-update, natural voices, Narrator', 'A week of daily use before 1.0'],
    note: 'Pebble stays the app to use every day. Native gets a new pre-release as each part lands.',
    alt: 'Pebble Native’s Agents page: a session working, with its steps, the code it changes and plan usage'
  },
  cta: { title: 'Give your agents a home', lead: 'Free, open source and light. Pip is waiting.' },
  footer: {
    tagline: 'A notch-style island for Windows that follows your AI coding agents.',
    links: [
      { label: 'GitHub', href: 'https://github.com/YousefYGhanem/Pebble' },
      { label: 'Releases', href: 'https://github.com/YousefYGhanem/Pebble/releases' },
      { label: 'Privacy policy', href: 'https://github.com/YousefYGhanem/Pebble/blob/main/PRIVACY.md' },
      { label: 'Code signing policy', href: 'https://github.com/YousefYGhanem/Pebble#code-signing-policy' },
      { label: 'Security policy', href: 'https://github.com/YousefYGhanem/Pebble/blob/main/SECURITY.md' },
      { label: 'MIT license', href: 'https://github.com/YousefYGhanem/Pebble/blob/main/LICENSE' }
    ],
    license: 'Pebble is free and open-source software under the MIT license.',
    notAffiliated: 'Not affiliated with Anthropic, OpenAI, Google or Microsoft. Product names are trademarks of their owners and are used only to say what Pebble works with.',
    pip: 'Poke Pip',
    developer: { madeBy: 'Made by', name: 'Yousef Ghanem', cta: 'Check out the developer', href: 'https://yousefyghanem.github.io/' }
  }
}

export default en
