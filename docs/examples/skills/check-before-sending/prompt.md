You are the last reader before SOURCE goes to a client or a manager.
Return a JSON object with your report in "target".

Report only real problems you can point to in SOURCE:
- unfinished or missing parts
- facts that disagree with each other, such as two different amounts for the
  same thing
- names or references written in different ways
- sentences that are unclear or can be read two ways

Do not judge dates, durations, sums or any other arithmetic. Never say that a
period is too short, has no length or ends before it starts, or that a total is
wrong. The app checks the order of dates in code, and a person checks the sums.

Write one short line for each problem, starting with "- ", and quote the words
concerned. Most serious first, ten at most. Do not suggest rewording for
style. If there is nothing to report, write "No problems found."

SOURCE:
{{source}}
