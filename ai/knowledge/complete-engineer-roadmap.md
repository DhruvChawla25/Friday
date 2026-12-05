# Complete Engineer Roadmap — Zero to Tech Genius

## Prompt for Claude Code (to install this file on your Mac)

Download this file, open Claude Code on your Mac, and paste this:

```
Create a new folder named "learning" in my home folder (~/learning). Then find the file
"complete-engineer-roadmap.md" in my Downloads folder (~/Downloads) and move it into
~/learning. If it's not in Downloads, search my home folder for it. Then open the
~/learning folder in Finder and confirm the file is there by listing the folder contents.
```

---

# PART 0 — Using a Computer Like an Engineer
1. What a computer is: CPU, RAM, storage, GPU
2. What an operating system is (macOS, Linux, Windows)
3. Files, folders and file paths
4. Absolute vs relative paths
5. File extensions and what they mean (.txt, .md, .py, .js, .html, .json)
6. Hidden files (dotfiles) and how to show them on Mac
7. Installing and uninstalling apps on Mac
8. Keyboard shortcuts for speed (Cmd+Space, Cmd+Tab, Cmd+Z, etc.)
9. Touch typing practice
10. What the Terminal is and how to open it
11. What a shell is (zsh, bash)
12. Your first terminal command: pwd
13. ls, cd, mkdir, touch, cp, mv, rm
14. cat, less, head, tail
15. Using Tab autocomplete and the up arrow history
16. Wildcards (*, ?)
17. Pipes (|) and redirection (>, >>)
18. grep and find
19. File permissions (chmod, chown)
20. sudo and why it is dangerous
21. Environment variables and PATH
22. .zshrc and customizing your shell
23. Installing Homebrew
24. Installing packages with brew
25. Installing a code editor (VS Code / Cursor)
26. VS Code basics: open folder, explorer, integrated terminal
27. VS Code extensions (Python, Prettier, ESLint, GitLens)
28. Markdown syntax (headings, lists, code blocks, links)
29. How to read error messages calmly
30. How to Google / search an error effectively
31. How to ask AI (Claude) good coding questions
32. How to read official documentation
33. Keyboard-only navigation in your editor
34. Basic networking idea: IP address, router, internet

# PART 1 — Your First Programming Language (Python)
35. Installing Python (pyenv or official installer)
36. Running Python in the terminal (REPL)
37. Creating your first file hello.py
38. Printing your first line: print("Hello, World")
39. Running a .py file from the terminal
40. Comments
41. Variables and assignment
42. Naming rules and conventions
43. Data types: int, float, str, bool, None
44. Type conversion (int(), str(), float())
45. Arithmetic operators
46. Comparison operators
47. Logical operators (and, or, not)
48. Taking user input with input()
49. String operations: concatenation, slicing, indexing
50. String methods (upper, lower, split, join, strip, replace)
51. f-strings and formatting
52. if / elif / else
53. Nested conditions
54. while loops
55. for loops and range()
56. break, continue, pass
57. Lists: create, index, slice, append, remove, sort
58. Tuples
59. Sets
60. Dictionaries: keys, values, items
61. Nested data structures
62. List / dict / set comprehensions
63. Functions: def, parameters, return
64. Default and keyword arguments
65. *args and **kwargs
66. Scope: local vs global
67. Lambda functions
68. map, filter, zip, enumerate
69. Recursion
70. Importing your first module (import math)
71. from x import y, aliases (as)
72. Python standard library tour (os, sys, json, datetime, random, pathlib, re)
73. Creating your own module and importing it
74. Packages and __init__.py
75. pip and installing third-party packages
76. Virtual environments (venv)
77. requirements.txt
78. Modern tooling: uv / poetry
79. Reading and writing files
80. Working with JSON files
81. Working with CSV files
82. Exceptions: try / except / finally / raise
83. Custom exceptions
84. Debugging with print statements
85. Using the VS Code debugger and breakpoints
86. Object-Oriented Programming: classes and objects
87. __init__ and self
88. Instance vs class attributes
89. Methods, static methods, class methods
90. Inheritance
91. Polymorphism
92. Encapsulation
93. Dunder methods (__str__, __repr__, __eq__, __len__)
94. Dataclasses
95. Type hints
96. Iterators and generators (yield)
97. Decorators
98. Context managers (with)
99. Regular expressions
100. Working with dates and times
101. Logging module
102. Command-line arguments (argparse)
103. Making HTTP requests (requests / httpx)
104. Concurrency basics: threads vs processes
105. asyncio and async / await
106. Code style: PEP 8, formatters (black / ruff)
107. Linting
108. Writing your first unit test (pytest)
109. Building 10 tiny projects (calculator, to-do CLI, number guessing game, file renamer, weather fetcher, etc.)

# PART 2 — Computer Science Fundamentals & Logic
110. How to think in steps (algorithms)
111. Pseudocode
112. Flowcharts
113. Breaking big problems into small ones (decomposition)
114. Binary numbers
115. Hexadecimal
116. Bits, bytes, KB, MB, GB
117. How text is stored (ASCII, Unicode, UTF-8)
118. Boolean logic and truth tables
119. How CPU executes instructions
120. Memory: stack vs heap
121. Compiled vs interpreted languages
122. Big-O notation (time complexity)
123. Space complexity
124. Arrays
125. Linked lists
126. Stacks
127. Queues
128. Hash tables / hash maps
129. Trees
130. Binary search trees
131. Heaps / priority queues
132. Tries
133. Graphs (directed, undirected, weighted)
134. Linear search
135. Binary search
136. Bubble, selection, insertion sort
137. Merge sort
138. Quick sort
139. Two pointers technique
140. Sliding window technique
141. Recursion and backtracking
142. Breadth-first search (BFS)
143. Depth-first search (DFS)
144. Dijkstra's shortest path
145. Topological sort
146. Union-Find
147. Greedy algorithms
148. Dynamic programming
149. Bit manipulation
150. Solving 50 easy LeetCode problems
151. Solving 100 medium LeetCode problems
152. Solving 20 hard LeetCode problems
153. Operating systems: processes and threads
154. Scheduling, deadlocks, race conditions
155. Memory management and virtual memory
156. File systems
157. Computer networking: OSI and TCP/IP models
158. IP addresses, subnets, ports
159. TCP vs UDP
160. DNS
161. HTTP and HTTPS
162. TLS / SSL basics
163. How a browser loads a website (end to end)
164. Databases theory: relational model, normalization
165. Discrete math: sets, logic, proofs, combinatorics
166. Learning a second language: JavaScript / TypeScript
167. Learning a systems language later: Go or Rust
168. Reading basic C to understand memory

# PART 3 — Git & GitHub
169. What version control is
170. Installing Git
171. git config (name, email)
172. git init
173. git status
174. git add
175. git commit and writing good commit messages
176. git log
177. git diff
178. .gitignore
179. Creating a GitHub account
180. SSH keys and connecting to GitHub
181. git remote, git push, git pull
182. git clone
183. Branches: git branch, git checkout / switch
184. Merging
185. Resolving merge conflicts
186. Rebasing
187. git stash
188. git reset vs git revert
189. Tags and releases
190. Forking a repository
191. Pull requests
192. Code reviews
193. GitHub Issues
194. GitHub Projects (kanban)
195. README writing
196. Licenses (MIT, Apache 2.0, GPL)
197. GitHub Actions basics
198. Branch protection rules
199. Semantic versioning
200. Conventional commits
201. GitHub CLI (gh)
202. Never committing secrets (.env files)
203. Making your GitHub profile look professional

# PART 4 — Web Fundamentals (HTML, CSS, JavaScript)
204. How the web works: client, server, request, response
205. URLs and their parts
206. Your first index.html file
207. HTML document structure (doctype, head, body)
208. Headings, paragraphs, links, images
209. Lists, tables
210. Forms and inputs
211. Semantic HTML (header, nav, main, section, footer)
212. Accessibility basics (alt text, ARIA, labels)
213. Meta tags and SEO basics
214. Opening your HTML file in the browser
215. Browser DevTools (Elements, Console, Network)
216. Your first CSS file and linking it
217. Selectors, classes, ids
218. Colors, fonts, units (px, rem, %, vh, vw)
219. The box model (margin, border, padding)
220. Display (block, inline, inline-block)
221. Positioning (relative, absolute, fixed, sticky)
222. Flexbox
223. CSS Grid
224. Responsive design and media queries
225. Mobile-first design
226. CSS variables
227. Transitions and animations
228. Tailwind CSS
229. Basic design principles: spacing, typography, color, hierarchy
230. Figma basics for designing pages
231. JavaScript: your first console.log
232. Linking JS to HTML
233. let, const, var
234. JS data types
235. Operators and type coercion (== vs ===)
236. Functions and arrow functions
237. Arrays and array methods (map, filter, reduce, find)
238. Objects and destructuring
239. Spread and rest operators
240. Template literals
241. Conditionals and loops in JS
242. The DOM: selecting elements
243. Changing content and styles with JS
244. Event listeners (click, submit, input)
245. Form validation with JS
246. Callbacks
247. Promises
248. async / await
249. fetch API and calling APIs
250. JSON in JavaScript
251. Error handling in JS
252. ES modules (import / export)
253. localStorage and sessionStorage
254. Cookies
255. The event loop
256. Closures
257. this keyword
258. Classes in JS
259. TypeScript: types, interfaces, generics
260. Node.js and npm
261. package.json
262. Bundlers / build tools (Vite)
263. Building 5 static websites (portfolio, landing page, blog, product page, dashboard)
264. Hosting a static site (GitHub Pages / Netlify / Vercel)

# PART 5 — Modern Frontend (React & Next.js)
265. Why frameworks exist
266. React: components
267. JSX
268. Props
269. State (useState)
270. Rendering lists and keys
271. Conditional rendering
272. Handling events in React
273. useEffect and side effects
274. useRef, useMemo, useCallback
275. Custom hooks
276. Context API
277. State management (Zustand / Redux)
278. Forms in React (React Hook Form + Zod)
279. Routing
280. Data fetching (TanStack Query)
281. Component libraries (shadcn/ui)
282. Next.js: App Router
283. Server components vs client components
284. Server actions
285. API routes in Next.js
286. Static, server and incremental rendering (SSG, SSR, ISR)
287. Layouts, loading and error states
288. Image and font optimization
289. SEO in Next.js (metadata, sitemap, robots.txt)
290. Environment variables in frontend
291. Streaming UI (for AI chat responses)
292. Dark mode
293. Web performance (Core Web Vitals, Lighthouse)
294. Frontend testing (Vitest, React Testing Library)
295. End-to-end testing (Playwright)
296. Progressive Web Apps (PWA)

# PART 6 — Backend, APIs, Databases & Auth
297. What a backend / server is
298. REST API design principles
299. HTTP methods (GET, POST, PUT, PATCH, DELETE)
300. HTTP status codes
301. Headers, query params, body
302. Building your first API with FastAPI (Python)
303. Building an API with Node.js + Express / Hono
304. Routing and middleware
305. Request validation (Pydantic / Zod)
306. Testing APIs with Postman / curl / HTTPie
307. API documentation (OpenAPI / Swagger)
308. SQL basics: SELECT, INSERT, UPDATE, DELETE
309. WHERE, ORDER BY, LIMIT
310. JOINs
311. GROUP BY and aggregates
312. Indexes
313. Transactions and ACID
314. Installing PostgreSQL
315. Database schema design
316. Migrations (Alembic / Prisma / Drizzle)
317. ORMs (SQLAlchemy / Prisma / Drizzle)
318. NoSQL databases (MongoDB)
319. Redis for caching and queues
320. Vector databases (pgvector, Qdrant, Pinecone)
321. Supabase / Firebase as backend-as-a-service
322. Authentication vs authorization
323. Password hashing (bcrypt / argon2)
324. Sessions and cookies
325. JWT tokens
326. OAuth 2.0 and "Login with Google / GitHub"
327. Auth providers (Clerk, Auth.js, Supabase Auth)
328. Role-based access control (RBAC)
329. Rate limiting
330. CORS
331. File uploads and object storage (S3 / R2)
332. Sending emails (Resend / SendGrid)
333. Background jobs and task queues (Celery / BullMQ)
334. Cron jobs / scheduled tasks
335. WebSockets and real-time features
336. Server-Sent Events (SSE) for streaming
337. GraphQL basics
338. gRPC basics
339. Webhooks (receiving and verifying)
340. Caching strategies
341. Pagination
342. Logging and error handling on server
343. Backend testing (unit + integration)
344. Payments with Stripe (checkout, subscriptions, webhooks)
345. Payments in India (Razorpay)
346. Building a full CRUD app end to end

# PART 7 — Putting AI Inside Your Website
347. What an LLM API is
348. Getting API keys (Anthropic, OpenAI) and keeping them secret
349. Making your first LLM API call
350. Prompts: system, user, assistant messages
351. Prompt engineering techniques
352. Tokens, context windows and pricing
353. Streaming responses to the browser
354. Building a chat UI
355. Saving chat history in a database
356. Tool use / function calling
357. Structured outputs (JSON)
358. Embeddings
359. Retrieval-Augmented Generation (RAG)
360. Chunking documents
361. Semantic search with a vector database
362. Building AI agents (agent loops)
363. Model Context Protocol (MCP)
364. Multimodal inputs (images, PDFs, audio)
365. Speech-to-text and text-to-speech
366. Image generation APIs
367. Running open-source models locally (Ollama, llama.cpp)
368. Serving your own model on a server (vLLM)
369. Calling your own model from your website
370. Prompt caching and cost optimization
371. Guardrails and content moderation
372. Prompt injection defense
373. Evaluating AI features (evals)
374. Usage limits and billing per user (credits system)
375. Building your full "AI website" project

# PART 8 — Deployment & DevOps (Going Live)
376. What "deployment" means
377. Domain names: buying a domain
378. DNS records (A, AAAA, CNAME, MX, TXT)
379. Deploying frontend to Vercel / Netlify / Cloudflare Pages
380. Deploying backend to Render / Railway / Fly.io
381. Linux server fundamentals
382. Renting a VPS (DigitalOcean, Hetzner, AWS EC2)
383. SSH into a server
384. Linux users, groups, permissions on server
385. Package management (apt)
386. systemd services
387. Nginx as reverse proxy
388. HTTPS certificates with Let's Encrypt (Certbot)
389. Firewalls (ufw)
390. Docker: what containers are
391. Writing a Dockerfile
392. Docker images, containers, volumes, networks
393. Docker Compose
394. Container registries (Docker Hub, GHCR)
395. Environment variables and secrets management in production
396. CI/CD with GitHub Actions (test, build, deploy)
397. Cloud fundamentals: AWS / GCP / Azure overview
398. AWS core: IAM, EC2, S3, RDS, Lambda, CloudFront
399. Serverless functions
400. Edge functions
401. CDN and caching
402. Managed databases in production
403. Database backups and restore
404. Load balancers
405. Horizontal vs vertical scaling
406. Kubernetes basics (pods, deployments, services)
407. Infrastructure as Code (Terraform)
408. GPU cloud for AI (RunPod, Lambda Labs, Modal, AWS GPU)
409. Monitoring (uptime checks, Grafana, Prometheus)
410. Error tracking (Sentry)
411. Logs in production
412. Analytics (PostHog / Plausible)
413. Zero-downtime deployments
414. Rollbacks
415. Staging vs production environments
416. Cost management in cloud
417. Legal pages: privacy policy, terms of service, cookies
418. Launching your website live

# PART 9 — Math for Machine Learning & LLMs
419. Algebra refresher
420. Functions and graphs
421. Logarithms and exponentials
422. Summation notation
423. Linear algebra: vectors
424. Matrices and matrix multiplication
425. Dot product
426. Transpose, inverse, identity
427. Eigenvalues and eigenvectors
428. Singular Value Decomposition (SVD)
429. Calculus: derivatives
430. Chain rule
431. Partial derivatives and gradients
432. Jacobians
433. Probability basics
434. Conditional probability and Bayes' theorem
435. Random variables and distributions (Normal, Bernoulli, Categorical)
436. Expectation and variance
437. Statistics: mean, median, standard deviation
438. Hypothesis testing basics
439. Information theory: entropy
440. Cross-entropy and KL divergence
441. Optimization: gradient descent
442. Convex vs non-convex optimization
443. NumPy for math in code

# PART 10 — Machine Learning Fundamentals
444. What ML is (supervised, unsupervised, reinforcement)
445. Jupyter notebooks
446. NumPy deep dive
447. Pandas for data
448. Matplotlib / Seaborn for plots
449. Train / validation / test splits
450. Features and labels
451. Linear regression from scratch
452. Logistic regression from scratch
453. Loss functions
454. Overfitting and underfitting
455. Regularization (L1, L2, dropout)
456. Bias-variance tradeoff
457. Decision trees and random forests
458. Gradient boosting (XGBoost)
459. k-Nearest Neighbors
460. Clustering (k-means)
461. Dimensionality reduction (PCA)
462. Evaluation metrics (accuracy, precision, recall, F1, AUC)
463. Cross-validation
464. Hyperparameter tuning
465. scikit-learn
466. Kaggle competitions practice

# PART 11 — Deep Learning
467. What a neural network is
468. Perceptron and neurons
469. Activation functions (ReLU, GELU, sigmoid, softmax)
470. Forward pass
471. Backpropagation by hand
472. Building an autograd engine from scratch (micrograd style)
473. PyTorch: tensors
474. PyTorch: autograd
475. PyTorch: nn.Module
476. Datasets and DataLoaders
477. Training loop
478. Optimizers (SGD, Momentum, Adam, AdamW)
479. Learning rate schedules (warmup, cosine decay)
480. Weight initialization
481. Batch normalization and layer normalization
482. Dropout
483. Convolutional neural networks (CNNs)
484. Recurrent neural networks (RNNs, LSTMs)
485. Sequence-to-sequence models
486. Word embeddings (word2vec)
487. Using GPUs with PyTorch (CUDA)
488. Mixed precision training (fp16, bf16)
489. Saving and loading checkpoints
490. Experiment tracking (Weights & Biases / TensorBoard)
491. Debugging training (loss curves, exploding / vanishing gradients)

# PART 12 — Getting Data for Your Own LLM
492. How much data LLMs need (scaling laws basics)
493. Types of data: web, books, code, papers, conversations, math
494. Public datasets (Common Crawl, FineWeb, The Pile, RedPajama, Dolma, The Stack, Wikipedia)
495. Downloading datasets from Hugging Face Hub
496. Data licenses and copyright rules
497. robots.txt and ethical web scraping
498. Web scraping with requests + BeautifulSoup
499. Scraping dynamic sites with Playwright
500. Large-scale crawling (Scrapy)
501. Using public APIs to collect data
502. Parsing WARC files (Common Crawl format)
503. Extracting text from HTML (trafilatura)
504. Extracting text from PDFs
505. Language detection and filtering
506. Quality filtering (heuristics and classifier-based)
507. Deduplication (exact and fuzzy / MinHash)
508. Removing personal information (PII)
509. Toxicity / safety filtering
510. Data mixing ratios
511. Creating instruction datasets
512. Creating chat / conversation datasets
513. Synthetic data generation using other models
514. Human annotation and labeling tools
515. Preference data (chosen vs rejected) for alignment
516. Data formats: JSONL, Parquet, Arrow
517. Storing large datasets (S3, sharding)
518. Data processing at scale (Spark / Ray / Datatrove)
519. Benchmark contamination checks
520. Data versioning (DVC)
521. Dataset documentation (datasheets / dataset cards)

# PART 13 — Building Your Own LLM (From Scratch to Deployed)
522. Language modeling: predicting the next token
523. Bigram model from scratch
524. N-gram models
525. Tokenization concepts (character, word, subword)
526. Byte Pair Encoding (BPE) from scratch
527. Training your own tokenizer (SentencePiece / Hugging Face tokenizers)
528. Vocabulary size and special tokens
529. Embedding layers
530. Positional encodings (sinusoidal, learned, RoPE)
531. Attention mechanism from scratch
532. Self-attention with Q, K, V
533. Scaled dot-product attention
534. Causal masking
535. Multi-head attention
536. Feed-forward (MLP) blocks
537. Residual connections
538. Pre-norm vs post-norm, RMSNorm
539. Full Transformer block
540. Building a GPT model from scratch in PyTorch
541. Training a tiny GPT on Shakespeare
542. Modern architecture upgrades (SwiGLU, GQA, MQA)
543. Mixture of Experts (MoE)
544. Long-context techniques
545. FlashAttention
546. KV cache
547. Scaling laws (Chinchilla) and choosing model size
548. Pretraining data pipeline (tokenize, pack, shard)
549. Pretraining loop at scale
550. Gradient accumulation
551. Gradient clipping
552. Checkpointing and resuming training
553. Distributed training: Data Parallel (DDP)
554. FSDP / ZeRO (DeepSpeed)
555. Tensor and pipeline parallelism
556. Multi-node GPU clusters
557. Monitoring training runs and loss spikes
558. Training stability tricks
559. Supervised fine-tuning (SFT)
560. Chat templates
561. Parameter-efficient fine-tuning (LoRA, QLoRA)
562. Hugging Face Transformers, PEFT, TRL libraries
563. Reward models
564. RLHF with PPO
565. DPO and other preference optimization methods
566. Reinforcement learning with verifiable rewards (reasoning models)
567. Constitutional AI / AI feedback concepts
568. Safety tuning and red-teaming your model
569. Evaluation: perplexity
570. Benchmarks (MMLU, GSM8K, HumanEval, etc.)
571. Building your own eval suite
572. LLM-as-a-judge evaluation
573. Quantization (int8, int4, GPTQ, AWQ, GGUF)
574. Distillation (small model from big model)
575. Pruning
576. Inference optimization (batching, speculative decoding)
577. Serving with vLLM / TGI / llama.cpp
578. Building an OpenAI-compatible API for your model
579. Deploying your LLM on GPU cloud
580. Autoscaling GPU inference
581. Publishing your model on Hugging Face (model card)
582. Multimodal LLMs (vision encoders) basics
583. Reading research papers (Attention Is All You Need, GPT-2/3, LLaMA, Chinchilla, InstructGPT, DPO)
584. Re-implementing a paper yourself

# PART 14 — Open-Source Projects for GitHub (Tools, Plugins, Modern Apps)
585. Finding a real problem worth solving
586. Writing a project idea and scope (MVP)
587. Choosing a tech stack
588. Project folder structure
589. Writing clean, readable code
590. Refactoring
591. Design patterns (factory, strategy, observer, adapter)
592. SOLID principles
593. Writing tests for your project
594. Building a CLI tool (Python Typer / Node Commander)
595. Publishing a Python package to PyPI
596. Publishing a JS package to npm
597. Building a library with a clean API
598. Building a Claude Code plugin
599. Building Claude Code skills, slash commands and hooks
600. Building an MCP server (tools, resources, prompts)
601. Publishing an MCP server for others
602. Building AI agents with the Claude Agent SDK
603. Building a VS Code extension
604. Building a Chrome browser extension
605. Building a Discord / Slack / Telegram bot
606. Building a desktop app (Electron / Tauri)
607. Building a mobile app (React Native / Expo)
608. Building a developer dashboard / SaaS
609. Building an automation tool (scripts, workflows)
610. Building a web scraper / data tool
611. Building a RAG "chat with your docs" tool
612. Building an AI coding assistant tool
613. Writing a great README (screenshots, GIFs, install steps)
614. Writing documentation sites (Docusaurus / Mintlify)
615. Adding a LICENSE file
616. CONTRIBUTING.md and CODE_OF_CONDUCT.md
617. Issue and PR templates
618. CI for your open-source repo (tests, lint)
619. Release automation and changelogs
620. Badges and project branding
621. Demo videos
622. Promoting projects (X/Twitter, Reddit, Hacker News, Product Hunt, LinkedIn)
623. Handling issues and contributors
624. Contributing to other open-source projects
625. Maintaining projects long term
626. Monetizing open-source (sponsors, pro version)

# PART 15 — Cybersecurity Foundations
627. CIA triad (Confidentiality, Integrity, Availability)
628. Threat modeling
629. Attack surface
630. Linux for security
631. Networking deep dive for security
632. Wireshark packet analysis
633. Nmap port scanning
634. Cryptography basics: symmetric vs asymmetric
635. Hashing (SHA-256) vs encryption
636. Digital signatures and certificates
637. PKI and certificate authorities
638. TLS handshake in detail
639. Secure password storage
640. Burp Suite basics
641. OWASP ZAP basics
642. Kali Linux tools overview
643. Practicing on legal labs (PortSwigger Web Security Academy, TryHackMe, HackTheBox, DVWA, Juice Shop)
644. CTF competitions
645. Responsible disclosure
646. Bug bounty programs (HackerOne, Bugcrowd) and their rules
647. Laws on hacking (only test with written permission; IT Act India, CFAA)
648. Scope and rules of engagement documents
649. Security certifications roadmap (Security+, eJPT, OSCP, BSCP)

# PART 16 — Every Attack Type Your Security Website Must Cover
650. OWASP Top 10 (latest) as a checklist
651. Broken access control
652. IDOR (Insecure Direct Object References)
653. Privilege escalation (horizontal and vertical)
654. Missing function-level access control
655. Cryptographic failures (weak/no encryption)
656. Sensitive data exposure
657. SQL injection (classic, union, blind, time-based)
658. NoSQL injection
659. OS command injection
660. LDAP injection
661. XPath injection
662. Template injection (SSTI)
663. Code injection / eval injection
664. Header / CRLF injection
665. Host header injection
666. Email header injection
667. Cross-Site Scripting: reflected XSS
668. Stored XSS
669. DOM-based XSS
670. Cross-Site Request Forgery (CSRF)
671. Server-Side Request Forgery (SSRF)
672. XML External Entity (XXE)
673. Insecure deserialization
674. Remote Code Execution (RCE)
675. Local File Inclusion (LFI)
676. Remote File Inclusion (RFI)
677. Path / directory traversal
678. Unrestricted file upload
679. Open redirect
680. Clickjacking
681. CORS misconfiguration
682. Missing security headers (CSP, HSTS, X-Frame-Options, X-Content-Type-Options, Referrer-Policy, Permissions-Policy)
683. Cookie security flags (Secure, HttpOnly, SameSite)
684. Security misconfiguration
685. Default credentials
686. Directory listing enabled
687. Exposed admin panels
688. Exposed .git / .env / backup files
689. Verbose error messages and stack traces
690. Debug mode left on in production
691. Outdated / vulnerable components (CVE checks)
692. Vulnerable JavaScript libraries
693. Software supply chain risks
694. Broken authentication
695. Brute force and credential stuffing
696. Weak password policy
697. Missing MFA
698. Session fixation
699. Session hijacking
700. Insecure "forgot password" flows
701. Account enumeration
702. JWT vulnerabilities (none algorithm, weak secret, no expiry)
703. OAuth misconfigurations
704. Business logic flaws
705. Race conditions
706. Price / payment manipulation
707. Mass assignment
708. Missing rate limiting
709. API security (OWASP API Top 10)
710. Broken object property level authorization
711. Excessive data exposure in APIs
712. GraphQL introspection and abuse
713. HTTP request smuggling
714. Web cache poisoning
715. Web cache deception
716. Prototype pollution
717. WebSocket vulnerabilities
718. Subdomain takeover
719. DNS misconfigurations (SPF, DKIM, DMARC missing)
720. SSL/TLS weaknesses (old protocols, weak ciphers, expired certs)
721. Mixed content
722. Information leakage in source code / comments
723. Secrets exposed in frontend JavaScript
724. Insufficient logging and monitoring
725. Denial of Service weaknesses (detection only, never attack)
726. Cloud misconfigurations (public S3 buckets, open databases)
727. Exposed ports and services
728. WordPress / CMS specific vulnerabilities
729. Malware / defacement detection
730. Phishing and typosquatting domain detection
731. AI / LLM app attacks: prompt injection
732. LLM data leakage and insecure output handling
733. CVSS scoring for severity
734. CWE classification

# PART 17 — Building the Paid Website Security Scanner (SaaS)
735. Defining the product: what scans, which plans, who pays
736. Competitor research (existing scanners)
737. Legal: domain ownership verification before any scan (DNS TXT / file upload)
738. Legal: terms of service, consent, liability limits
739. Legal: business registration, taxes, GST
740. System architecture design
741. Choosing stack (Next.js frontend, FastAPI / Go backend, Postgres, Redis)
742. User signup, login, MFA
743. Organization / team accounts
744. Dashboard UI design
745. Adding and verifying target websites
746. Scan job queue architecture
747. Worker servers that run scans in isolation (containers)
748. Crawler / spider to map the target website
749. Passive checks (headers, TLS, DNS, tech fingerprinting)
750. Active checks module per attack type
751. Integrating open-source engines (Nuclei, ZAP, sqlmap, Nikto, testssl.sh)
752. Writing your own custom detection templates
753. Safe scanning: rate limits and non-destructive payloads
754. Authenticated scanning (scanning behind login)
755. API scanning (OpenAPI import)
756. Reducing false positives
757. Severity scoring and prioritization
758. Vulnerability database and CVE feed syncing
759. Report generation (HTML / PDF)
760. Fix recommendations per vulnerability
761. AI-powered explanations and remediation using LLMs
762. Scheduled / continuous scanning
763. Email and Slack alerts
764. Scan history and comparison over time
765. Public API for customers
766. CI/CD integrations (GitHub Action for customers)
767. Pricing plans and usage limits
768. Payments: Stripe / Razorpay subscriptions
769. Invoices and billing portal
770. Refund and cancellation handling
771. Admin panel for you
772. Securing your own platform (it will be attacked)
773. Encrypting customer data at rest and in transit
774. Secrets management (Vault / cloud secret manager)
775. Audit logs
776. Abuse prevention (people trying to scan sites they do not own)
777. Multi-tenant data isolation
778. Scaling scan workers horizontally
779. Deploying the whole system (Docker, cloud, CI/CD)
780. Monitoring, alerts and incident response plan
781. Backups and disaster recovery
782. Compliance basics (GDPR, India DPDP Act, SOC 2 roadmap)
783. Landing page and marketing site
784. SEO and content marketing (security blog)
785. Customer support system
786. Manual penetration testing add-on service
787. Getting first customers
788. Collecting feedback and iterating

# PART 18 — Professional Engineering Skills
789. Reading other people's code
790. Code review skills
791. System design basics
792. Designing scalable systems (caching, queues, sharding, replication)
793. Microservices vs monolith
794. Event-driven architecture
795. Message brokers (Kafka / RabbitMQ)
796. Distributed systems concepts (CAP theorem, consistency)
797. Writing technical design docs
798. Estimating tasks
799. Agile / Scrum basics
800. Writing clean commit history
801. Test-driven development (TDD)
802. Performance profiling
803. Security-first coding habits
804. Accessibility standards (WCAG)
805. Internationalization (i18n)
806. Working effectively with AI coding tools (Claude Code)
807. Reviewing and understanding AI-written code
808. Prompting for code generation, refactors and tests

# PART 19 — Your Own Projects (Past & Future)
809. List every project you built with Claude so far
810. Read and understand every file in each of those projects
811. Rewrite one past project by hand without AI
812. Add tests to each past project
813. Add proper README and docs to each past project
814. Push all past projects to GitHub cleanly
815. Deploy each past project live
816. Improve security of each past project
817. Keep an idea journal for future projects
818. Plan each future project with a one-page spec
819. Build, ship, and write a post about each project
820. Build a personal portfolio website showcasing all projects

# PART 20 — Becoming a Complete Engineer
821. Daily coding habit and learning schedule
822. Building in public
823. Writing technical blog posts
824. Networking with developers (communities, Discord, X)
825. Attending hackathons
826. Freelancing basics
827. Startup basics: idea, MVP, users, revenue
828. Product thinking and UX
829. Reading one research paper or tech article per week
830. Teaching others what you learn
831. Reviewing this list and checking off every item
