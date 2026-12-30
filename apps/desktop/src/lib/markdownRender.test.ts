import { describe, expect, it } from 'vitest';
import { renderMarkdownToHtml } from './markdownRender';

describe('renderMarkdownToHtml', () => {
  it('renders headings, GFM tables, task lists, blockquotes, KaTeX and Shiki code blocks', async () => {
    const markdown = [
      '# Papyrion',
      '',
      '| Col A | Col B |',
      '| --- | --- |',
      '| 1 | 2 |',
      '',
      '- [x] Done task',
      '- [ ] Open task',
      '',
      '> A quoted line.',
      '',
      'Inline math $E = mc^2$ here.',
      '',
      '$$',
      '\\int_0^1 x^2 \\, dx',
      '$$',
      '',
      '```ts',
      'const answer: number = 42;',
      '```',
    ].join('\n');

    const html = await renderMarkdownToHtml(markdown);

    expect(html).toContain('<h1>Papyrion</h1>');
    expect(html).toContain('<table>');
    expect(html).toContain('<th>Col A</th>');
    expect(html).toContain('<td>1</td>');
    expect(html).toContain('<blockquote>');
    expect(html).toContain('type="checkbox"');
    expect(html).toContain('disabled');
    expect(html).toContain('checked');
    expect(html).toContain('class="katex"');
    expect(html).toContain('katex-display');
    expect(html).toContain('class="shiki');
    expect(html).toContain('answer');

    // Tables/code/math remain visible after sanitization.
    expect(html).not.toContain('<script');
  });

  it('transforms wikilinks and board embeds into sanitized elements', async () => {
    const html = await renderMarkdownToHtml(
      'See [[Notes/Architecture|Architecture]] and\n\n![[Boards/System.excalidraw]]',
    );
    expect(html).toContain('class="papyrion-wikilink"');
    expect(html).toContain('data-target="Notes/Architecture"');
    expect(html).toContain('>Architecture</a>');
    expect(html).toContain('class="papyrion-board-embed"');
    expect(html).toContain('data-board-path="Boards/System.excalidraw"');
  });

  it('strips script tags, event handlers, and javascript: URLs', async () => {
    const markdown = [
      '<script>alert(1)</script>',
      '',
      '<img src=x onerror=alert(1)>',
      '',
      '[bad link](javascript:alert(1))',
      '',
      '<a href="javascript:alert(1)">raw bad link</a>',
      '',
      '![bad image](javascript:alert(1))',
      '',
      'Safe **bold** text.',
    ].join('\n');

    const html = await renderMarkdownToHtml(markdown);
    const lower = html.toLowerCase();
    expect(lower).not.toContain('<script');
    expect(lower).not.toContain('onerror');
    expect(lower).not.toContain('javascript:');
    expect(lower).not.toContain('vbscript:');
    expect(html).toContain('<strong>bold</strong>');
  });
});
