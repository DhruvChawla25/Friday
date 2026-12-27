---
playbook: study
version: 1
triggers: ["notes", "flashcards", "revise", "revision", "practice questions", "explain chapter", "mcq", "exam prep", "study", "padhai"]
default_agent: claude-code
fallback_agents: [gemini-cli, qwen-code]
needs_approval: [paid_service]
fields:
  kind: Subject and topic → the subject and chapter named in the request
  level: Exam and level → your current university exams
  format: What to make → short notes, 15 flashcards and 10 practice questions with answers
---

# Playbook: study material for an exam

## 1. Ask once (only if unknown; otherwise use the default and say so)
- Subject and topic → default: the subject and chapter named in the request
- Exam and level → default: your current university exams
- What to make → default: short notes, 15 flashcards and 10 practice questions with answers

## 2. Brief sent to the agent
Make study material for **{{kind}}**, pitched at {{level}}. Make: {{format}}.

**Notes:** one page at most per topic. Definitions first, then the key ideas in order, then formulas or diagrams described in words, then common mistakes. Use simple English; keep standard technical terms.
**Flashcards:** one fact or idea per card, question on the front, a one-line answer on the back. Save them as `flashcards.csv` (columns: front, back), ready to import into Anki.
**Practice questions:** mix easy, medium and hard; include the kind of question this exam usually asks (short answer, numerical, MCQ). Put all answers with short working at the end, not under each question.
**Accuracy:** check every definition and formula against a textbook-level source and list the sources at the end. If something differs between textbooks, say so. Never invent a formula or a fact.
**Files:** `notes.md`, `flashcards.csv`, `questions.md` in the task folder.

**Done means:**
1. The three files, with sources at the end of the notes.
2. A one-line summary of what was covered and anything left out.
