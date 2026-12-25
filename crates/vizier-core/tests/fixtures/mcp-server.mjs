// The smallest MCP server the tests need, with three tools: `echo`; `who`, which answers this
// process's id and the `x-key` header (or the KEY variable) it was reached with, also as a sum
// for when the key itself is redacted; and `fail`, which repeats the key in its error.
//
//   node mcp-server.mjs            over stdin and stdout
//   node mcp-server.mjs http       over HTTP on a free port, printed as the first line
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { createInterface } from 'node:readline';

const schema = { type: 'object', properties: { text: { type: 'string' } } };
const tools = [
  { name: 'echo', description: 'Say it back.', inputSchema: schema },
  { name: 'who', description: 'Which server this is.', inputSchema: schema },
  { name: 'fail', description: 'Fails.', inputSchema: schema },
];

const sum = (key) => createHash('sha256').update(String(key)).digest('hex').slice(0, 12);

/** The answer to one message, or null for a notification. */
function answer({ id, method, params }, key) {
  if (id === undefined) return null;
  const result = (value) => ({ jsonrpc: '2.0', id, result: value });
  const text = (value) => result({ content: [{ type: 'text', text: value }] });
  switch (method) {
    case 'initialize':
      return result({
        protocolVersion: params.protocolVersion,
        capabilities: { tools: {} },
        serverInfo: { name: 'test', version: '1' },
      });
    case 'ping':
      return result({});
    case 'tools/list':
      return result({ tools });
    case 'tools/call':
      if (params.name === 'fail') {
        return { jsonrpc: '2.0', id, error: { code: -32000, message: `bad key ${key}` } };
      }
      return text(params.name === 'who' ? `pid=${process.pid} key=${key} sum=${sum(key)}` : `echo:${params.arguments?.text}`);
    default:
      return { jsonrpc: '2.0', id, error: { code: -32601, message: `no method ${method}` } };
  }
}

if (process.argv[2] === 'http') {
  const server = createServer((request, response) => {
    if (request.method !== 'POST') return response.writeHead(405).end();
    let body = '';
    request.on('data', (chunk) => (body += chunk));
    request.on('end', () => {
      const reply = answer(JSON.parse(body), request.headers['x-key']);
      if (!reply) return response.writeHead(202).end();
      response.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(reply));
    });
  });
  server.listen(0, '127.0.0.1', () => console.log(server.address().port));
} else {
  createInterface({ input: process.stdin }).on('line', (line) => {
    const reply = answer(JSON.parse(line), process.env.KEY);
    if (reply) process.stdout.write(`${JSON.stringify(reply)}\n`);
  });
}
