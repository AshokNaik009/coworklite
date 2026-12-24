export function fieldNames(text: string) {
  return [
    ...new Set(
      [...text.matchAll(/\{\{([a-z][a-z0-9_]{0,47})\}\}/g)].map((m) => m[1]),
    ),
  ];
}

export function fillPreview(text: string, values: Record<string, string>) {
  return text.replace(
    /\{\{([a-z][a-z0-9_]{0,47})\}\}/g,
    (raw, k) => values[k]?.trim() || raw,
  );
}

export async function skillFiles(files: File[]) {
  const required = ["skill.toml", "prompt.md", "output.schema.json"];
  if (
    files.length !== 3 ||
    !required.every((name) => files.some((f) => f.name === name))
  ) {
    throw Error(
      "Select skill.toml, prompt.md and output.schema.json together.",
    );
  }
  if (files.some((f) => f.size > 65536))
    throw Error("Each file must be smaller than 64 KiB.");
  return Object.fromEntries(
    await Promise.all(files.map(async (f) => [f.name, await f.text()])),
  );
}
