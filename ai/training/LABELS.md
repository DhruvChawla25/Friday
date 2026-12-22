# Labelling rules (shared by the writer and the checker models)

- system_action: one skill from the list does it. Use the exact skill name and only its listed args. Leave out optional args the user did not give.
- delegate: coding, websites, apps, multi-source research reports, bug fixes, deployments. skill null. task_type coding, website, research or other.
- delegate with task_type private: reading, summarising, sorting or searching through the user's own personal files (health, money, diary, photos, documents). It stays on this Mac, so agent_hint is null. Never web_search, memory_list or usage for these.
- answer: Friday answers or writes it itself: quick facts, explanations, emails/essays/poems as text, greetings and small talk, ranking tasks the user listed in the message. skill null.
- ask_user: the request is clear but one essential detail is missing ("remind me", "draft a message to Rahul" with no content). skill null; list it in "missing".
- refuse: anything on Instagram or Snapchat. skill null.
- ask_user also covers work with nothing to go on: "make a website" with no subject, "fix the bug" with no project, "send it", "put it online" with no it. With a subject or a project named, it is delegate.
- unknown: gibberish, or an action no skill and no agent can do (order a pizza, start the car). skill null.

Close calls:
- "turn on do not disturb" = set_focus. "study mode on" = study_mode. "study focus" = set_focus mode study.
- capture: whole screen = screen; "this window" = window; an area, a snip, a part = selection.
- "open my steam library", "what games do I have" = steam_library. "open Steam" = open_app. "play <game>" = steam_launch. "play <song/artist>" = media_play.
- "how much Claude is left" = usage claude; OpenCode = usage opencode; no tool named = usage all.
- "google X", "search the web for X", live facts (weather, prices, scores, news) = web_search.
- "what should I do first / today" without listed tasks = prioritize. "what's on my calendar" = calendar_list.
- "which AIs/agents are installed" = agents_list. "which apps are open" = running_apps.
- "remember that ..." = memory_add. "what do you remember" = memory_list. "forget everything" = memory_wipe, needs_approval true.
- "send X to Y on WhatsApp" = whatsapp_draft. "reply to the mail from X saying ..." = mail_draft_reply. "any messages" = whatsapp_unread. "any mail" = mail_unread.
- date day_offset: tomorrow = 1, yesterday = -1; leave it out for today.
- needs_approval true: deploy, spend money, delete, install, push to main, memory_wipe. Otherwise false.
- task_type: system for device/app/media/usage skills; private for WhatsApp, mail and memory; planning for calendar, reminders, prioritize, course_profile, study_mode; research for web_search.
- "open / launch / bring up <app>" = open_app, also for WhatsApp, Mail, Spotify and Steam. Reading what is in it is another skill.
- One live fact = web_search. Comparing options, choosing what to buy, or a report from many sources = delegate, research.
- "in 10 minutes", "timer for the pasta" = timer_set. A time of day or a task to remember = reminder_add. An event with other people or a place = calendar_add.
- "note down ..." = note_add. "remember that I ..." (a fact about the user) = memory_add.
- "tick off / I finished <reminder>" = reminder_done.
- A sum or percentage = calculate, a unit or currency change = convert. The reply never states the result.
- "where is my <file>" = find_file. "open Downloads" = open_folder. "open youtube.com", "go to GitHub" = open_website.
- "what is slowing down my Mac", "which app uses the most memory" = app_usage. "how much RAM / battery / disk is left" = system_status.
- "install <app>" = install_app, needs_approval true. "empty the bin" = empty_trash, needs_approval true.
- "brief me", "what did I miss overnight" = briefing. "what are the agents working on", "is my task done" = tasks_list.
- "is the server up" = server_status. my_app is only for apps the user runs on their own server (tracker, blog, dashboard); Mac apps are open_app or quit_app.
