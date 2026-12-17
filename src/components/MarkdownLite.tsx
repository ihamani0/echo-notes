import { Fragment, type ReactNode } from "react";
import { cx } from "./ui";

interface MarkdownLiteProps {
  markdown: string;
  /** Shows a blinking caret after the last block while notes are streaming. */
  streaming?: boolean;
  compact?: boolean;
  className?: string;
}

type Block =
  | { type: "heading"; level: number; text: string }
  | { type: "paragraph"; lines: string[] }
  | { type: "list"; ordered: boolean; start: number; items: string[] }
  | { type: "quote"; lines: string[] }
  | { type: "code"; lines: string[] }
  | { type: "rule" };

const INLINE_SOURCE =
  "(\\*\\*[^*\\n]+\\*\\*|`[^`\\n]+`|~~[^~\\n]+~~|\\*[^*\\n]+\\*|\\[[^\\]\\n]+\\]\\([^)\\s]+\\))";

function renderInline(text: string, keyPrefix: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const regex = new RegExp(INLINE_SOURCE, "g");
  let lastIndex = 0;
  let index = 0;
  let match: RegExpExecArray | null;

  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIndex) nodes.push(text.slice(lastIndex, match.index));
    const token = match[0];
    const key = `${keyPrefix}-${index++}`;

    if (token.startsWith("**") && token.endsWith("**") && token.length > 4) {
      nodes.push(
        <strong key={key} className="font-semibold text-zinc-50">
          {renderInline(token.slice(2, -2), key)}
        </strong>,
      );
    } else if (token.startsWith("`") && token.endsWith("`") && token.length > 2) {
      nodes.push(
        <code
          key={key}
          className="rounded-md border border-white/10 bg-white/[0.06] px-1 py-0.5 font-mono text-[0.85em] text-indigo-200"
        >
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith("~~") && token.endsWith("~~") && token.length > 4) {
      nodes.push(
        <del key={key} className="text-zinc-500">
          {renderInline(token.slice(2, -2), key)}
        </del>,
      );
    } else if (token.startsWith("*") && token.endsWith("*") && token.length > 2) {
      nodes.push(
        <em key={key} className="italic text-zinc-300">
          {renderInline(token.slice(1, -1), key)}
        </em>,
      );
    } else if (token.startsWith("[")) {
      const split = token.indexOf("](");
      const label = token.slice(1, split);
      const url = token.slice(split + 2, -1);
      nodes.push(
        <span
          key={key}
          title={url}
          className="text-indigo-300 underline decoration-indigo-400/40 underline-offset-2"
        >
          {label}
        </span>,
      );
    } else {
      nodes.push(token);
    }

    lastIndex = match.index + token.length;
  }

  if (lastIndex < text.length) nodes.push(text.slice(lastIndex));
  return nodes;
}

function isBlockStart(line: string): boolean {
  const trimmed = line.trim();
  return (
    trimmed.startsWith("```") ||
    /^#{1,6}\s+/.test(trimmed) ||
    /^>\s?/.test(trimmed) ||
    /^[-*+]\s+/.test(trimmed) ||
    /^\d+[.)]\s+/.test(trimmed) ||
    /^([-*_])(?:\s*\1){2,}\s*$/.test(trimmed)
  );
}

function parseBlocks(markdown: string): Block[] {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();
    if (!trimmed) {
      i++;
      continue;
    }

    const fence = /^```(\S*)\s*$/.exec(trimmed);
    if (fence) {
      const codeLines: string[] = [];
      i++;
      while (i < lines.length && !/^```\s*$/.test(lines[i].trim())) {
        codeLines.push(lines[i]);
        i++;
      }
      if (i < lines.length) i++;
      blocks.push({ type: "code", lines: codeLines });
      continue;
    }

    const heading = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    if (heading) {
      blocks.push({ type: "heading", level: heading[1].length, text: heading[2].trim() });
      i++;
      continue;
    }

    if (/^([-*_])(?:\s*\1){2,}\s*$/.test(trimmed)) {
      blocks.push({ type: "rule" });
      i++;
      continue;
    }

    if (/^>\s?/.test(trimmed)) {
      const quoteLines: string[] = [];
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        quoteLines.push(lines[i].replace(/^\s*>\s?/, ""));
        i++;
      }
      blocks.push({ type: "quote", lines: quoteLines });
      continue;
    }

    if (/^\s*[-*+]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*+]\s+/, ""));
        i++;
      }
      blocks.push({ type: "list", ordered: false, start: 1, items });
      continue;
    }

    const ordered = /^\s*(\d+)[.)]\s+/.exec(line);
    if (ordered) {
      const start = Math.min(9999, Math.max(1, parseInt(ordered[1], 10) || 1));
      const items: string[] = [];
      while (i < lines.length) {
        const item = /^\s*\d+[.)]\s+(.*)$/.exec(lines[i]);
        if (!item) break;
        items.push(item[1]);
        i++;
      }
      blocks.push({ type: "list", ordered: true, start, items });
      continue;
    }

    const paragraph: string[] = [trimmed];
    i++;
    while (i < lines.length) {
      const next = lines[i];
      if (!next.trim()) break;
      if (isBlockStart(next)) break;
      paragraph.push(next.trim());
      i++;
    }
    blocks.push({ type: "paragraph", lines: paragraph });
  }

  return blocks;
}

function renderListItem(item: string, key: string): ReactNode {
  const task = /^\[( |x|X)\]\s+(.*)$/.exec(item);
  if (!task) return renderInline(item, key);
  const done = task[1].toLowerCase() === "x";
  return (
    <>
      <span
        aria-hidden="true"
        className={cx(
          "mr-1.5 inline-flex h-3.5 w-3.5 translate-y-[2px] items-center justify-center rounded-[4px] border text-[9px] font-bold",
          done
            ? "border-indigo-400/60 bg-indigo-500/30 text-indigo-100"
            : "border-white/20 bg-white/[0.03] text-transparent",
        )}
      >
        ✓
      </span>
      <span className={done ? "text-zinc-400" : undefined}>{renderInline(task[2], key)}</span>
    </>
  );
}

export function MarkdownLite({
  markdown,
  streaming = false,
  compact = false,
  className,
}: MarkdownLiteProps) {
  const blocks = parseBlocks(markdown);

  const headingClass = (level: number) => {
    if (level === 1) {
      return compact
        ? "mb-1.5 mt-3 text-[13px] font-semibold tracking-tight text-zinc-50 first:mt-0"
        : "mb-2 mt-4 text-[15px] font-semibold tracking-tight text-zinc-50 first:mt-0";
    }
    if (level === 2) {
      return compact
        ? "mb-1 mt-2.5 text-xs font-semibold text-zinc-100 first:mt-0"
        : "mb-1.5 mt-3 text-[13.5px] font-semibold text-zinc-100 first:mt-0";
    }
    return compact
      ? "mb-1 mt-2 text-[11px] font-semibold uppercase tracking-wide text-zinc-300 first:mt-0"
      : "mb-1 mt-2.5 text-xs font-semibold uppercase tracking-wide text-zinc-300 first:mt-0";
  };

  return (
    <div
      className={cx(
        "break-words",
        compact ? "text-xs leading-[1.6]" : "text-[13px] leading-[1.65]",
        streaming && "md-streaming",
        className,
      )}
    >
      {blocks.map((block, index) => {
        const key = `b-${index}`;
        switch (block.type) {
          case "heading": {
            const Tag = `h${Math.min(block.level, 4)}` as "h1" | "h2" | "h3" | "h4";
            return (
              <Tag key={key} className={headingClass(block.level)}>
                {renderInline(block.text, key)}
              </Tag>
            );
          }
          case "paragraph":
            return (
              <p key={key} className={cx(compact ? "my-1.5" : "my-2", "first:mt-0 last:mb-0")}>
                {block.lines.map((line, lineIndex) => (
                  <Fragment key={lineIndex}>
                    {lineIndex > 0 ? <br /> : null}
                    {renderInline(line, `${key}-${lineIndex}`)}
                  </Fragment>
                ))}
              </p>
            );
          case "list": {
            const ListTag = block.ordered ? "ol" : "ul";
            return (
              <ListTag
                key={key}
                start={block.ordered ? block.start : undefined}
                className={cx(
                  "my-2 space-y-1 pl-5 first:mt-0 last:mb-0 marker:text-indigo-300/70",
                  block.ordered ? "list-decimal" : "list-disc",
                  compact ? "text-xs" : "text-[13px]",
                )}
              >
                {block.items.map((item, itemIndex) => (
                  <li key={itemIndex} className="pl-0.5">
                    {renderListItem(item, `${key}-${itemIndex}`)}
                  </li>
                ))}
              </ListTag>
            );
          }
          case "quote":
            return (
              <blockquote
                key={key}
                className="my-2 border-l-2 border-indigo-400/50 pl-3 text-zinc-400 first:mt-0 last:mb-0"
              >
                {block.lines.map((line, lineIndex) => (
                  <Fragment key={lineIndex}>
                    {lineIndex > 0 ? <br /> : null}
                    {renderInline(line, `${key}-${lineIndex}`)}
                  </Fragment>
                ))}
              </blockquote>
            );
          case "code":
            return (
              <pre
                key={key}
                className={cx(
                  "scroll-slim my-2 overflow-x-auto rounded-xl border border-white/[0.08] bg-black/30 p-3 font-mono leading-relaxed text-zinc-200 first:mt-0 last:mb-0",
                  compact ? "text-[11px]" : "text-[11.5px]",
                )}
              >
                <code>{block.lines.join("\n")}</code>
              </pre>
            );
          case "rule":
            return <hr key={key} className="my-3 border-white/10" />;
        }
      })}
      {streaming && blocks.length === 0 ? <span className="md-caret" aria-hidden="true" /> : null}
    </div>
  );
}
