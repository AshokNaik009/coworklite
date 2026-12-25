# Translating a whole document in the background

Proposal, not built. Research and measurements from 25 December 2026.

**Verdict:** feasible for version 1 with the two models we already ship, as a
background job that produces a checked draft. It is not feasible to skip the
human reviewer.

## What we measured

M1 Max, invented English clauses into Arabic. These are small samples: they show
what goes wrong, not how often.

| Test | Gemma 4 E4B (Reader) | Qwen3.5 9B (Doer) |
| --- | --- | --- |
| Writing speed | 64 tokens a second | 37 tokens a second |
| Translating 8 clauses | Good on ordinary clauses; invented a company name | Worse: called the tenant the landlord, turned "sublet" into "let", left half an English word |
| Reviewing 9 planted errors | Caught 3 | Caught 6 |
| False alarms on 5 correct clauses | 0 | 0 |

- An 18-paragraph lease took 22 seconds in the app without a review step.
- Giving Gemma the names first stopped it inventing a company.
- Qwen missed an invented company name, a dropped list and "sublet" becoming "let". Code can check names. The other two need a person.

So the Reader translates, the Doer reviews, and code checks facts and names.

## What published work says

| Finding | What we do |
| --- | --- |
| [DelTA](https://arxiv.org/html/2410.08143v1) translates in order and carries a names list, a summary and the last few sentences. Consistency rose by about 4 points on average, with mixed results on a 7B model. | Carry names, terms and the text before. Skip the summary. |
| [GRAFT](https://arxiv.org/html/2507.03311v1) uses four agents and a graph. Its 7-8B versions scored well below its 70B ones. | Do not copy the graph. Our models are the small kind. |
| [Refining long documents](https://aclanthology.org/2026.acl-long.268.pdf): fix paragraph by paragraph. A weak model refining a stronger one's text makes it worse. | The reviewer reports problems and never rewrites. |
| [Translate again](https://arxiv.org/pdf/2506.04521): one more pass brings most of the gain, further passes little. | One retry, then a person. |
| A public [translation skill](https://github.com/senshinji/claude-translation-skill) settles terms first and ranks errors: invented, omitted, term, accuracy. | Same order in our own prompt. No text was copied. |

## The job

1. **Split.** One chunk is a paragraph, cell or text box, stored in the `segment` table, which already exists with its states and queue index.
2. **Names and terms.** The Reader lists them once for the document. The person can correct them before the run.
3. **Translate.** The Reader works through the queue in order, with names, terms and the paragraph before.
4. **Check.** Code compares numbers, dates, codes and names. A failure is retried once with the finding.
5. **Review.** The Doer translates the Arabic back and reports a changed party, duty or condition.
6. **Repair.** A reported chunk is translated once more. The version with fewer findings stays.
7. **Assemble.** The app writes a new Arabic copy, keeps the original, and opens both in Translation mode with the open findings.

Each step is a small worker in code, not a free-running agent. All of them share
one graphics chip, so running several at once would not be faster. Finishing all
translation before review starts also means one model in memory at a time.

The queue survives quitting the app, and the person can keep working meanwhile.
Estimate for 10 pages (about 150 paragraphs): 3 minutes to translate and 5 to
review on this Mac. Slower Macs are untested.

## Limits

- Headers, footers, and paragraphs holding fields or pictures stay in English and are listed.
- Bold or coloured words inside a paragraph may lose their formatting.
- Before release: 50 real-style clauses scored by a sworn translator.
- Worth testing as the Reader: [TranslateGemma](https://arxiv.org/pdf/2601.09012), tuned for translation. On its authors' English to Arabic test the 4B version scores 3.43 against 4.49 for plain Gemma 3 4B (lower is better). We have not compared it with Gemma 4.
