# Generative-AI (LLM) tutors and chatbots for learning: evidence as of December 2026

Compiled 2026-12-10 from web-search results only (28 searches; no pages opened). Tags: [abstract] = the search result gave the paper's own abstract or page; [secondary] = numbers came from a news, blog or summary page describing the paper; [carried] = confirmed in the earlier first-pass file (ai_tutors_2023_2026.md), whose own banner said findings were abstract-level search extracts, not re-checked here. Source type given for each: peer-reviewed / preprint or working paper / company report; commercial interest noted. Many numbers below are unverified against full texts.

## 1. Trials with measured learning outcomes

### Takeaway
Trial results split by design and by whether learning was tested without the AI. Open-access chatbots raised practice performance but lowered later unaided performance (Bastani 2025); guided, answer-withholding, teacher- or system-regulated tutors gave gains or parity in several short trials (Kestin 2025, Nigeria, Rori, Eedi/LearnLM in-the-moment), but the largest 2026 field trials found small, null or negative effects on delayed or broad outcomes (Khanmigo Tennessee, a 2,379-student US university trial, the larger Eedi trial). Low voluntary use of the tutor is a recurring finding.

### Cited Findings
**Positive or mixed, with a structured tutor**
- Bastani, Bastani, Sungu, Ge, Kabakci & Mariman, PNAS 122(26), 2025 (peer-reviewed; some authors at Wharton/Penn, no stated product interest) — field experiment, ~1,000 Turkish high-school maths students; GPT Base (ChatGPT-like), GPT Tutor (safeguarding prompts) and no access. Access raised practice scores; when access was removed, GPT Base students scored 17% lower than never-had-access controls; GPT Tutor largely mitigated the harm [carried; abstract-level] — [PNAS](https://doi.org/10.1073/pnas.2422633122); [Wharton](https://knowledge.wharton.upenn.edu/article/without-guardrails-generative-ai-can-harm-education)
- Kestin, Miller, Klales, Milbourne & Ponti, Scientific Reports, June 2025 (peer-reviewed; Harvard authors built the tutor) — crossover RCT, Harvard physics course for life-science majors (194 enrolled; analysed N=142 AI vs N=174 active-learning per the carried file); median post-test 4.5 vs 3.5; gains about double, in less time [carried]. Tutor was tuned: brief responses, one step at a time, no full solutions, instructor-supplied answers [secondary, KQED]. Caveats: one institution, two topics, short term, comparison was a well-taught active-learning class; retention not assessed; Kestin suggests pre-class use [secondary: Hechinger, KQED] — [DOI](https://doi.org/10.1038/s41598-025-97652-6); [KQED](https://www.kqed.org/mindshift/64694/an-ai-tutor-helped-harvard-students-learn-more-physics-in-less-time)
- De Simone, Tiberti, Barron, Manolio, Mosuro & Dikoru, World Bank PRWP 11125, May 2025 (working paper; World Bank, program run with Microsoft Copilot/GPT-4, partners may have interest) — RCT, nine public schools, Benin City, Edo State, Nigeria; six-week after-school English programme, pairs, up to two 90-minute sessions weekly (about 13 hours in all); teachers supplied curriculum-linked prompts; effect 0.23 SD on English (main outcome), 0.31 SD on composite test; the blog says 0.24 SD English and ~0.3 SD overall [abstract + secondary]. The carried file's "1.5–2 years of schooling" equivalence was not re-confirmed. Attendance disrupted by flooding and strikes; whether results transfer to regular classes is open — [World Bank page](https://openknowledge.worldbank.org/entities/publication/15e1ff08-15ae-4f7a-b2a8-d146e6c113ee/full); [blog](https://blogs.worldbank.org/en/developmenttalk/addressing-the-learning-crisis-with-generative-ai--lessons-from-)
- Henkel, Horne-Robinson, Kozhakhmetova & Lee, 2024 (arXiv; conference series; preprint-level; Rising Academies, the developer, is an author affiliation, so commercial interest) — Rori WhatsApp maths tutor, ~1,000 students grades 3–9, 11 Ghanaian schools, 8 months, two 30-minute sessions weekly; effect size 0.36–0.37 [carried] — [arXiv](https://arxiv.org/abs/2402.09809)
- Wang, Ribeiro, Robinson, Loeb & Demszky, "Tutor CoPilot" (arXiv Oct 2024; EdWorkingPaper Nov 2025; preprint; Stanford/Eedi-adjacent tutoring partner) — RCT of live AI support for human tutors; arXiv abstract cites 900 tutors/1,800 students (J-PAL lists 783/1,013); +4 percentage points topic mastery, +9 p.p. for students of lower-rated tutors; ~$20 per tutor per year [carried] — [arXiv](https://arxiv.org/abs/2410.03017)
- Google/Fab AI, Sierra Leone: pre-registered RCT, 1,763 junior secondary students, 8 weeks; at least 12 hours of Guided Learning use improved maths, "50th to 64th percentile" [secondary; company blog; Google commercial interest; not independently reviewed] — [Google blog](https://blog.google/products-and-platforms/products/education/impact-studies-uk-italy/)
- LearnLM Team & Eedi, arXiv 29 Dec 2025 (preprint; Google DeepMind, company research) — exploratory RCT, N=165, UK secondary schools; human-supervised LearnLM tutor at least matched human tutors; +5.5 p.p. on novel problems in the next topic [carried; Google blog repeats] — [arXiv](https://arxiv.org/abs/2512.23633v1)
- Eedi/Google larger trial (preprint dated Oct 2026; company-affiliated; reported in The 74): 1,179 students, 10 UK schools, 10 weeks; after a wrong answer students got standard remediation, human tutor chat, or AI tutor with human review; follow-up questions correct 56–58% with any tutoring vs 43% for standard remediation; AI matched human tutors in the moment [secondary]. A broad standardised maths test after 10 weeks showed no effect of either tutoring type, and on a delayed test AI-tutored students scored about the same as static practice [secondary; the carried file and a news digest say this; the actual delayed-test numbers were not seen]. Students solved about 14 problems per session with AI tutoring vs about 19 with static hints; about one in five never replied to the tutor; human monitoring "not scalable" [secondary] — [The 74](https://www.the74million.org/article/five-things-you-should-know-about-new-ai-tutor-study/); [Google blog](https://blog.google/products-and-platforms/products/education/impact-studies-uk-italy/); [preprint PDF](https://services.google.com/fh/files/misc/learnlm_oct26.pdf)
- Journal of Economic Education 2026 (peer-reviewed; abstract not seen in full): four-section macroeconomics RCT; all treatment groups beat control, with combined course-built Gen-AI tutor plus group work best [secondary] — [DOI](https://doi.org/10.1080/00220485.2026.2695361)

**Null or negative large trials (2026)**
- "One Click Away: AI Tutoring with Khanmigo in a Two-Year School Experiment", Oreopoulos & Low, NBER WP 35620, Aug 2026 (working paper; independent academics, Khan Academy involved as partner) — cluster RCT, 18 Hamilton County, Tennessee middle schools; Khanmigo set to coach, not answer; about +1.3 national percentile ranks per term (0.06–0.08 SD per year; ~0.14 SD for a full year of active participation), similar to Khan Academy practice without AI; year 1 showed no reliable effect (rostering and testing-system delays); students messaged the tutor on about a third of practice days and in 17% of error sessions, mostly with bare answers or suggested prompts; authors: engagement is the binding constraint [abstract + secondary: Chalkbeat, KQED] — [NBER](https://www.nber.org/papers/w35620); [Chalkbeat](https://www.chalkbeat.org/2026/08/25/ai-tutoring-students-khanmigo-khan-academy-engagement-study/)
- Oreopoulos, Liut, Sungu & Low, "Making AI Tutoring Productive", NBER WP 35621 / EdWorkingPaper 26-1552, Aug 2026 (working paper) — more than 6,000 Hamilton County middle-school students randomized to AI vs computer-assisted-learning-only, mastery vs non-mastery, two topics; delayed test one week later. AI users went slower and attempted fewer questions but were more accurate once they attempted; mastery requirement alone did not improve delayed learning; best delayed result when AI was built into the mastery workflow, only marginally significant and limited to practised material [abstract + secondary] — [NBER](https://www.nber.org/papers/w35621)
- EdWorkingPaper 26-1598 (2026, working paper): randomized trial, 2,379 undergraduates, 30 instructors, one large US public university; access to a course-integrated AI tutor lowered final grades by 0.27–0.37 SD and LMS participation by 0.90 SD; larger losses for first-generation students [carried + secondary] — [EdWorkingPapers](https://edworkingpapers.com/sites/default/files/ai26-1598.pdf)
- Rismanchian, "Faster Completion, Less Learning" (June 2026 working paper, not peer reviewed; observational): ALEKS platform, 3.2 million interactions over a decade; time on word problems fell after ChatGPT's release (about 31% among high-school students, 27% college by late 2025 per Hechinger), time on graph problems did not; returned to prior levels under proctoring. Cannot prove AI use [secondary] — [Future-Ed](https://www.future-ed.org/math-students-may-learn-less-using-ai/); [Hechinger](https://hechingerreport.org/proof-points-ai-eroding-math-skills/)

**Other trials and experiments**
- Poulidis & Bastani, "Self-Regulated AI Use Hinders Long-Term Learning" (preprint; INSEAD/Penn): three-month study in chess clubs; on-demand AI tutor access gave less than half the gains of system-controlled automatic tips (30% vs 64%); motivated learners still over-relied [secondary, Wharton article only; sample size and venue not seen] — [Wharton](https://knowledge.wharton.upenn.edu/article/when-does-ai-assistance-undermine-learning/)
- Dai et al., "How Students Use AI Feedback Matters", arXiv May 2025 (preprint): two RCTs, 387 high-school physics students; mandatory AI feedback helped low performers (d=0.673) but hurt medium and high performers; on-demand use helped high performers (d=0.378) and lowered self-regulation among low performers (d=-0.383) [secondary, third-party summary; verify] — [arXiv](https://arxiv.org/abs/2505.08672)
- Lehmann, Cornelius & Sting, arXiv Sept 2024 (v2 Mar 2025; preprint): two pre-registered lab experiments; no overall effect of LLM access on learning; generating solutions hurt understanding, asking for explanations helped; widened the prior-knowledge gap [carried] — [arXiv](https://arxiv.org/abs/2409.09047)
- Kumar, Rothschild, Goldstein & Hofman, SSRN Dec 2023 (AIED 2025): pre-registered, 1,200 participants; LLM explanations beat answer-only, most for those who attempted first [carried] — [SSRN](https://papers.ssrn.com/abstract=4641653)
- Pardos & Bhandari, PLoS ONE 19(5), 2024 (peer-reviewed): N=274; ChatGPT hints produced gains over no help, not different from human-tutor hints; 32% of hints failed quality checks before mitigation [carried] — [DOI](https://doi.org/10.1371/journal.pone.0304013)
- Kazemitabaar et al., CHI 2023 (peer-reviewed): 69 novices aged 10–17, Codex vs none, 45 coding tasks, immediate post-test and one-week retention test; Codex group slightly higher but not significant; those with higher pre-test scores did significantly better on retention if they had Codex [abstract + secondary] — [arXiv](https://arxiv.org/abs/2302.07427)
- Fan et al., "Beware of Metacognitive Laziness" (arXiv Dec 2024; secondary sources say BJET; journal date unconfirmed): 117 university students with ChatGPT, human expert, writing-analytics tool or no tool; ChatGPT group improved essays most, but knowledge gain and transfer did not differ; motivation similar; SRL processes centred on ChatGPT [abstract + secondary] — [arXiv](https://arxiv.org/abs/2412.09315v1)
- Darvishi, Khosravi, Sadiq, Gašević & Siemens, Computers & Education 210, 2024 (peer-reviewed): RCT, 1,625 students in 10 courses, peer-review task; AI prompts improved review quality but students relied on rather than learned from them; quality fell when the AI was removed; adding self-regulation checklists did not beat AI alone [abstract] — [Adelaide](https://digital.library.adelaide.edu.au/items/99e9a0ee-4feb-405c-8e66-062c6b67aa11)
- Shen & Tamkin, "How AI impacts skill formation", arXiv Jan 2026 (preprint; written by an Anthropic Fellow with Anthropic's Tamkin, company interest): randomized trial of developers learning the Trio asynchronous library, about 51 participants; AI group averaged about 50% on a no-AI quiz vs about 65–67% for hand-coding (p=0.010 in one version); speed gain not significant; largest gap on debugging; six use patterns: generation-then-comprehension, hybrid code-explanation and conceptual inquiry retained better; delegation, progressive reliance and iterative AI debugging worse; some patterns had only four people [abstract + secondary; blog versions differ on the exact percentage] — [arXiv](https://arxiv.org/abs/2601.20245); [Anthropic](https://www.anthropic.com/research/AI-assistance-coding-skills)

### Inferences
- Pattern across trials: gains appear where the AI is constrained (answer-withholding, teacher prompts, system-timed help, human review) and where the outcome is near the practised material; harms appear when learners can freely get answers and are then tested without the AI.
- Most positive results are short (6–10 weeks), many are developer-run, and most do not test delayed retention without the AI; the 2026 independent-ish large field trials are much weaker than the early lab and pilot results.

### Gaps
- No full texts were read; sample sizes in the carried entries are from search extracts. Nigeria "1.5–2 years" claim and Tutor CoPilot sample discrepancy remain unreconciled.
- Eedi delayed-test and standardised-test numbers not seen. The Poulidis paper's venue and N not seen. Journal of Economic Education trial's N not seen.
- Stanford/others' 2025–2026 trials beyond those listed may exist; one extended search on 2026 RCTs surfaced only the above plus registered trials without results (nursing, nephrology) and a GCSE science micro-randomised study (arXiv 2609.14789; not read).

## 2. Meta-analyses and reviews of ChatGPT-style tools

### Takeaway
Early meta-analyses reported large positive effects, but the field's methodological critics say the underlying studies are short, confounded media comparisons often tested with the AI available, and the best-known one (Wang & Fan 2025) has been retracted.

### Cited Findings
- Wang & Fan, Humanities and Social Sciences Communications, May 2025 (peer-reviewed): ChatGPT meta-analysis reporting positive learning effects; Springer Nature retracted it on 22 April 2026, citing discrepancies in the meta-analysis raised by Ingebrigtsen and Lukic; the notice gave few specifics [secondary: TechSpot, GovTech] — [TechSpot](https://techspot.com/news/112303-major-chatgpt-education-study-retracted-after-flaws-found.html). The pooled effect size was not obtained here; do not cite the numbers as valid.
- Deng et al., Computers & Education 227, 105224, 2025 (peer-reviewed): systematic review and meta-analysis of experimental studies of ChatGPT, 2022–2024; one source says 69 studies, Lawson et al. say 62; positive associations with several outcomes but not self-efficacy; pooled effect not seen [secondary] — [UMPI summary](https://www.umpi.edu/ctl/?p=5058). A different Deng et al. paper, "ChatGPT in education" (Computers & Education 212, 105265) also exists; do not conflate.
- Weidlich et al., "ChatGPT in Education: An Effect in Search of a Cause", Journal of Computer Assisted Learning, 2025 (peer-reviewed): media-comparison designs confound instructional method with technology; audit of Deng et al.'s primary studies found only a small minority met three "non-negotiable" considerations; gains cannot yet be confidently attributed to ChatGPT [abstract + secondary] — [OU repository](https://research.ou.nl/en/publications/chatgpt-in-education-an-effect-in-search-of-a-cause/)
- Lawson, Martella, Weidlich, Mulders & Buchner, "Color Me Confounded", Computers & Education (accepted June 2026): extends the critique to Deng et al. and Wang & Fan; commentary notes missing power analyses and ChatGPT often allowed during post-tests [secondary] — [PDF](https://learninglab.uni-due.de/sites/default/files/1-s2.0-S0360131526001405-main.pdf)
- Doo & Park, IRRODL 2026: 22 publications, moderate positive effect on achievement, g=0.573 [secondary]; a Tang et al. generative-AI meta-analysis found no moderation by level, sample size, duration or domain [secondary] — [IRRODL](https://www.irrodl.org/index.php/irrodl/article/view/8775/6374)

### Inferences
- Pooled positive effects of ~0.5+ SD are inconsistent with the 2026 field trials (0.0–0.14 SD or negative) and should be treated as upper bounds from weak designs.

### Gaps
- Deng et al.'s pooled effect size and the reason for the Wang & Fan retraction were not found.

## 3. Evidence of harm

### Takeaway
Experimental and survey evidence consistently links unguided AI use to less effort and weaker unaided performance, but several of the best-known studies are small, short, self-reported or correlational.

### Cited Findings
- Bastani 2025, Darvishi 2024, Shen & Tamkin 2026, Poulidis & Bastani, EdWorkingPaper 26-1598 and Rismanchian 2026: see section 1.
- Stadler, Bannert & Sailer, Computers in Human Behavior 160, 2024 (peer-reviewed): 91 university students, LLM vs Google search on a science question; LLM users reported lower cognitive load on all three types but gave weaker reasoning and justifications; variety of recommendations equal [secondary] — [TUM](https://www.edtech.tum.de/?p=2430)
- Lee et al. (Microsoft Research/CMU), CHI 2025 (peer-reviewed; Microsoft commercial interest): survey of 319 knowledge workers, 936 examples; self-reported lower critical-thinking effort with AI; those confident in a task scrutinise output more, those less comfortable assume it is adequate; self-report, not measured skill loss [abstract + secondary] — [paper](https://advait.org/files/lee_2025_ai_critical_thinking_survey.pdf)
- Gerlich, Societies 15(1):6, Jan 2025 (peer-reviewed, MDPI): negative correlation between AI tool use and critical thinking, mediated by cognitive offloading; younger people more dependent; correlational. The 666-participant figure from memory was not confirmed [abstract] — [DOI](https://doi.org/10.3390/soc15010006)
- Kosmyna et al., "Your Brain on ChatGPT", MIT Media Lab, arXiv Jun 2025 / 2601.00856 (preprint): essay-writing with EEG; 54 participants in sessions 1–3, split LLM/search/brain-only (18 each), only 18 in session 4. Criticism: small sample, count mismatch (55 vs 54), unclear EEG connectivity criteria and unexplained figures (Stankovic et al., arXiv Dec 2025 comment); authors themselves say it cannot show lasting harm; press said 60 recruited (unresolved) [secondary] — [arXiv](https://arxiv.org/abs/2601.00856v1); [Sci Am](https://www.scientificamerican.com/article/does-using-chatgpt-really-change-your-brain-activity/)
- Prather et al., "The Widening Gap", ICER 2024 (peer-reviewed): 21 lab sessions, eye tracking and interviews; some novices accelerated; struggling novices had metacognitive difficulties compounded and new ones introduced [abstract] — [arXiv](https://arxiv.org/abs/2405.17739)

### Inferences
- The harm mechanism is consistent: reduced effortful processing when the AI supplies the answer. But the "brain" and survey papers are weak evidence about durable skill loss; the controlled unaided-test studies (Bastani, Shen & Tamkin, Darvishi) are the strongest.

### Gaps
- Kazemitabaar CodeAid 2024 and Fan et al.'s journal publication not confirmed beyond what is above. Gerlich sample size not confirmed.

## 4. Design features and tutor quality

### Takeaway
Models by default tend to be fluent but weak pedagogically, and often fail to detect or correctly handle student errors. Design that withholds answers, regulates help timing and makes learners attempt first is associated with better outcomes, but evidence for each single feature is thin and mostly comes from different, non-comparable studies.

### Cited Findings
- Tack & Piech, "The AI Teacher Test", EDM 2022 (peer-reviewed): Blender and GPT-3 vs human teachers; models good at conversational uptake, behind humans on pedagogical ability [secondary] — [arXiv](https://arxiv.org/abs/2205.07540)
- Wang, Zhang, Robinson, Loeb & Demszky, "Bridging the Novice-Expert Gap via Models of Decision-Making" (arXiv 2310.10648; first titled "Step-by-Step Remediation of Students' Mathematical Mistakes"; ReMath): 700 real tutoring conversations annotated with error, strategy and intention; GPT-4 and Llama-2-70b responses still below experienced teachers [abstract + secondary] — [arXiv](https://arxiv.org/abs/2310.10648)
- Macina et al., MathTutorBench, EMNLP 2025 (peer-reviewed; ETH): solving ability does not translate to good teaching; specialised tutoring models retain pedagogy deeper into a dialogue while general models lose it [secondary] — [ACL](https://aclanthology.org/2025.emnlp-main.11). MathDial (Macina et al., 2023) described only as teacher-student dialogues grounded in multi-step maths problems; details not confirmed.
- Jurenka et al. (Google), LearnLM-Tutor, arXiv May 2024 (v4 Dec 2025; company report): educators and learners preferred it to prompt-tuned Gemini on several dimensions; follow-up "LearnLM: Improving Gemini for Learning" (arXiv 2412.16429; company): expert raters preferred LearnLM by 31% over GPT-4o, 11% over Claude 3.5 Sonnet, 13% over Gemini 1.5 Pro [secondary] — [arXiv](https://arxiv.org/abs/2407.12687); [arXiv](https://arxiv.org/abs/2412.16429)
- Error rates: Pardos & Bhandari 32% of hints failed checks; a February 2025 HCI paper found 90% of LLM tutor dialogues high quality but only 56.6% entirely correct; a GPT-4 college-algebra feedback study found 35% of feedback passed automated helpfulness checks and accuracy dropped with multiple errors; MathEDU (4,048 annotated student solutions) documents "hallucination-induced misjudgment" (wrong reasoning marked correct); a Sept 2025 paper reports LLMs struggle to spot errors even with a reference solution (arXiv 2509.01395) [secondary] — [MathEDU](https://arxiv.org/abs/2505.18056); [2509.01395](https://arxiv.org/html/2509.01395v1)
- Design contrasts supported by trials: guardrails vs none (Bastani); system-timed vs on-demand help (Poulidis & Bastani); attempt-first and explanation-seeking vs solution generation (Kumar; Lehmann; Shen & Tamkin patterns); mandatory vs on-demand depending on prior achievement (Dai); teacher-written prompts (Nigeria); human-in-the-loop review (Eedi/LearnLM); mistake-triggered tutoring that helped the next attempt (Oreopoulos et al.).
- Usage limits and low uptake: Khanmigo 17% of error sessions; about a fifth of Eedi students never replied — see section 1.

### Inferences
- Accurate error detection is a prerequisite for "checking the learner's work", and the reported detection and correctness rates (roughly 35–57% on strict criteria) mean unsupervised tutors can mislead.

### Gaps
- No clean factorial test of single features (hints vs Socratic vs withholding) was found; MathDial details and the Wang et al. numbers were not seen.

## 5. Who benefits, engagement, retention

### Takeaway
Prior knowledge and self-regulation moderate effects: stronger or more experienced learners often benefit from open access, weaker ones need structure, though findings conflict by study. Engagement with the tutor is low in the field, and long-term retention data are nearly absent.

### Cited Findings
- Prior knowledge: Kazemitabaar 2023 (high pretest benefited on retention); Lehmann 2024 (gap widened); Prather 2024 (struggling novices hurt); Lee 2025 (confidence drives scrutiny); Dai 2025 (mandatory help good for low performers, harmful for others — opposite direction to the others on who needs open access); EdWorkingPaper 26-1598 (first-generation students lost more); Gerlich (younger users more dependent, correlational).
- Age and subject: trials span Grades 3–9 maths (Ghana, Turkey, Tennessee, UK), secondary English (Nigeria), university physics, economics, coding; no subject-by-age pattern can be drawn.
- Engagement/novelty: Khanmigo low voluntary use; Eedi non-response; Kestin suggests pre-class use; year 1 vs year 2 in Tennessee showed larger effect later, not a novelty decay [secondary].
- Retention: only one-week (Kazemitabaar; Oreopoulos et al. delayed test) and 10-week Eedi standardised test were seen; no months-long retention after AI use.

### Inferences
- Evidence is too thin to say which learners benefit; the safest statement is that unguided help risks harming those least able to self-regulate.

### Gaps
- No trial seen with retention beyond a few weeks; no cross-study moderator evidence beyond tiny subgroups.

## 6. What the AI developers publish about learning use (company reports)

### Takeaway
Developers report usage patterns and ship "learning" modes, but none of the pages seen reports an independent learning-outcome trial of those modes except Google's own studies.

### Cited Findings
- Anthropic Education Report, April 2025 (company report): about one million anonymised Claude.ai conversations from university accounts; 39.3% creating and improving educational content, 33.5% technical explanations or solutions for assignments; computer science 36.8% of conversations vs 5.4% of US degrees; some direct-answer requests flagged as integrity concerns. Claude "learning mode" (Claude for Education) uses Socratic questions rather than answers; no outcome trial seen. Separate Aug 2025 report on educators (~74,000 conversations) [secondary] — [Anthropic](https://www.anthropic.com/news/anthropic-education-report-how-university-students-use-claude)
- Anthropic AI Fluency Index (Feb 2026) and the coding-skills study (Jan 2026): see section 1; headline numbers not seen for the Index.
- OpenAI study mode (July 2025): built from custom system instructions with teachers and pedagogy experts; OpenAI says it is working with Stanford SCALE to study learning outcomes; no controlled outcome study seen; informal reviews mixed [secondary] — [OpenAI](https://openai.com/index/chatgpt-study-mode/)
- Google Guided Learning in Gemini and LearnLM: see Sierra Leone, Eedi and LearnLM entries; Google reports an Oct 2026 UK/Italy studies page [secondary; company] — [Google blog](https://blog.google/products-and-platforms/products/education/impact-studies-uk-italy/)

### Inferences
- Developer-reported results are a mix of usage statistics and own-product trials; treat as company claims.

### Gaps
- Google's Italy study, OpenAI's SCALE results and Anthropic Index numbers were not retrieved.

## What this means for an AI tutor's design

Rules supported by evidence (strength varies; mostly single studies):
1. Do not give the answer on demand; use guardrails that give hints and withhold solutions. Bastani 2025 (GPT Tutor largely removed the 17% harm); Kestin 2025 (short steps, no full solutions); Khanmigo set to coach (but small effect).
2. Require the learner to attempt first, and favour explanation-seeking over solution generation. Kumar 2023; Lehmann 2024; Shen & Tamkin 2026 (conceptual inquiry and generation-then-comprehension kept learning).
3. Let the system, not the learner, time the help. Poulidis & Bastani (30% vs 64% gains; secondary only).
4. Trigger tutoring on mistakes and tie it to practice structure. Oreopoulos et al. 2026 (AI plus mastery workflow only marginal delayed gain); Eedi trials (in-the-moment gain, no broad-test gain).
5. Put a teacher or human reviewer in the loop and use teacher-written prompts. Nigeria 2025; Eedi/LearnLM; Tutor CoPilot (live support for tutors, strongest for weaker tutors).
6. Verify tutor output and student-work checking; build in answer keys. Pardos & Bhandari (32% failed hints); MathEDU and 2509.01395 (error detection unreliable); only 56.6% fully correct dialogues in one study.
7. Adjust scaffolding to prior achievement. Dai 2025 and Kazemitabaar 2023 (direction contested; verify).
8. Design for uptake: students often ignore tutors. Khanmigo (17% of error sessions), Eedi non-response.
9. Test learning without the AI, and with delayed tests. Bastani, Darvishi, Shen & Tamkin used unaided tests; Weidlich/Lawson critiques.

Behaviours to avoid:
- Open-ended answer-giving chat as a learning tool (Bastani GPT Base; Lehmann solution generation).
- Delegation-style use patterns and iterative AI debugging (Shen & Tamkin).
- On-demand, learner-controlled help for learners who over-rely (Poulidis; Dai low performers).
- Treating practice performance with AI as learning (Bastani; Fan: essay score up, knowledge unchanged).
- Relying on pooled meta-analytic effects (Wang & Fan retracted) or on short-term EEG/survey studies as proof of harm (Kosmyna critique; Lee self-report).
- Assuming a pedagogical system prompt makes a general model a reliable checker of student work.
