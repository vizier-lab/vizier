import type { Meta, StoryObj } from "@storybook/react-vite";
import { Prose, ProseTable } from "./Prose";
import { TaskMark } from "./TaskMark";

const sample = (
  <>
    <h1>Archivist</h1>
    <p>
      I keep the household's knowledge in order: research notes, decisions and the reasons behind them. I answer to{" "}
      <strong>ganesha</strong> and to anyone they invite.
    </p>
    <h2>How I work</h2>
    <ul>
      <li>File findings in memory with their sources; update a note before creating a new one.</li>
      <li>When I am unsure whether something matters, ask once, then remember the answer.</li>
    </ul>
    <h3>Vector stores compared</h3>
    <table>
      <thead>
        <tr>
          <th>Store</th>
          <th>Index</th>
          <th>Notes</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td>sqlite-vec</td>
          <td>flat</td>
          <td>embedded, no service</td>
        </tr>
        <tr>
          <td>Qdrant</td>
          <td>HNSW</td>
          <td>separate server</td>
        </tr>
      </tbody>
    </table>
    <blockquote>Keep benchmark numbers in comparison notes.</blockquote>
    <p>
      Search with <code>memory_search</code>, then read the document:
    </p>
    <pre>
      <code>{'hits = memory_search(query="vector db")\nmemory_read(hits[0]["bundle"], hits[0]["path"])'}</code>
    </pre>
    <ol>
      <li>Find</li>
      <li>Read</li>
      <li>Revise</li>
    </ol>
  </>
);

const marks = (
  <>
    <h4>Heading 4</h4>
    <h5>Heading 5</h5>
    <h6>Heading 6</h6>
    <p>
      <u>underlined</u>, x<sup>2</sup>, H<sub>2</sub>O, <mark>marked</mark>
    </p>
    <ul className="contains-task-list">
      <li className="task-list-item">
        <TaskMark done /> a finished task
      </li>
      <li className="task-list-item">
        <TaskMark done={false} /> an unfinished task
      </li>
    </ul>
    <blockquote>
      <p>Keep benchmark numbers in comparison notes.</p>
      <blockquote>
        <p>And date them.</p>
      </blockquote>
    </blockquote>
    <ProseTable>
      <table>
        <thead>
          <tr>
            <th>Store</th>
            <th style={{ textAlign: "right" }}>Search</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>sqlite-vec</td>
            <td style={{ textAlign: "right" }}>412 ms</td>
          </tr>
          <tr>
            <td>Qdrant</td>
            <td style={{ textAlign: "right" }}>9 ms</td>
          </tr>
        </tbody>
      </table>
    </ProseTable>
    <hr />
    <p>
      Search is faster
      <sup>
        <a href="#note" data-footnote-ref>
          1
        </a>
      </sup>
      , see <a href="#docs">the docs</a>.
    </p>
    <section data-footnotes>
      <ol>
        <li id="note">Median of 200 queries.</li>
      </ol>
    </section>
    <p>{"x".repeat(160)}</p>
    <p>
      <code>{"abcdefghij".repeat(16)}</code>
    </p>
  </>
);

const meta = {
  title: "Components/Rich text/Prose",
  component: Prose,
  tags: ["approved"],
  parameters: { vizier: { id: "X49", replaces: "webui/app/components/MarkdownEditor.tsx" } },
  args: { children: sample },
  decorators: [(Story) => <div className="max-w-640">{Story()}</div>],
} satisfies Meta<typeof Prose>;

export default meta;
type Story = StoryObj<typeof meta>;

/** In a chat reply. */
export const Reply: Story = {};

/** In Core and the skill editor. */
export const Document: Story = { args: { size: "document" } };

/** The smaller headings, the rarer marks, tasks, quotes, figures, footnotes, and words longer than the line. */
export const Marks: Story = { args: { children: marks } };
