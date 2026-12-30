import { useEffect, useRef, useState } from 'react';
import type { ChangeEvent, RefObject } from 'react';
import { Download, FolderOpen, Printer } from 'lucide-react';
import { Button, Input, Modal, Select, Tabs } from '@papyrion/ui';
import type {
  ExportFormat,
  ExportRequest,
  ExportResult,
  HtmlExportOptions,
  MarkdownExportOptions,
  PageOrientation,
  PaperSize,
  PdfLayoutOptions,
  ProjectSummary,
  ProjectZipOptions,
} from '@papyrion/shared';
import { errorMessage, getTransport, isTauriRuntime } from '../../lib/transport';
import { pickDirectory, pickSavePath } from '../../lib/dialogs';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useUiStore } from '../../stores/useUiStore';
import { useToastStore } from '../../stores/useToastStore';
import { useI18n, tGlobal } from '../../i18n/useI18n';

const FORMAT_TABS = [
  { id: 'pdf', label: 'PDF' },
  { id: 'html', label: 'HTML' },
  { id: 'markdown', label: 'Markdown' },
  { id: 'project_zip', label: 'Project ZIP' },
];

const FORMAT_LABELS: Record<ExportFormat, string> = {
  pdf: 'PDF',
  html: 'HTML',
  markdown: 'Markdown',
  project_zip: 'Project ZIP',
};

const DEFAULT_PDF: PdfLayoutOptions = {
  paperSize: 'A4',
  orientation: 'portrait',
  marginTopMm: 20,
  marginRightMm: 20,
  marginBottomMm: 20,
  marginLeftMm: 20,
  includeHeaderFooter: false,
};

const DEFAULT_HTML: HtmlExportOptions = {
  selfContained: true,
  includeToc: false,
};

const DEFAULT_MARKDOWN: MarkdownExportOptions = {
  bundleAssets: false,
  convertWikilinks: false,
};

const DEFAULT_PROJECT_ZIP: ProjectZipOptions = {
  includeGitFolder: false,
  includeVersionHistory: false,
};

function clampMargin(value: number): number {
  if (!Number.isFinite(value)) return 20;
  return Math.min(Math.max(value, 0), 200);
}

function parseMargin(raw: string): number {
  if (raw.trim() === '') return 0;
  const parsed = Number(raw);
  return Number.isFinite(parsed) ? parsed : 0;
}

function fileStem(path: string | null | undefined): string {
  if (!path) return 'document';
  const name = path.split('/').pop() ?? path;
  const idx = name.lastIndexOf('.');
  const stem = idx > 0 ? name.slice(0, idx) : name;
  return stem || 'document';
}

function slugify(name: string): string {
  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
  return slug || 'project';
}

function extensionFor(format: ExportFormat, markdown: MarkdownExportOptions): string {
  switch (format) {
    case 'pdf':
      return '.pdf';
    case 'html':
      return '.html';
    case 'markdown':
      return markdown.bundleAssets ? '.zip' : '.md';
    case 'project_zip':
      return '.zip';
  }
}

function joinPath(root: string, name: string): string {
  const trimmed = root.replace(/[\\/]+$/, '');
  const sep = root.includes('\\') && !root.includes('/') ? '\\' : '/';
  return `${trimmed}${sep}${name}`;
}

function suggestOutputPath(
  format: ExportFormat,
  project: ProjectSummary | null,
  docPath: string | null | undefined,
  markdown: MarkdownExportOptions,
): string {
  const ext = extensionFor(format, markdown);
  if (format === 'project_zip') {
    const filename = `${slugify(project?.name ?? 'project')}-export${ext}`;
    return project?.rootPath ? joinPath(project.rootPath, filename) : filename;
  }
  const filename = `${fileStem(docPath)}${ext}`;
  return project?.rootPath ? joinPath(project.rootPath, filename) : filename;
}

function filtersFor(
  format: ExportFormat,
  markdown: MarkdownExportOptions,
): Array<{ name: string; extensions: string[] }> {
  switch (format) {
    case 'pdf':
      return [{ name: 'PDF Document', extensions: ['pdf'] }];
    case 'html':
      return [{ name: 'HTML Document', extensions: ['html', 'htm'] }];
    case 'markdown':
      return markdown.bundleAssets
        ? [{ name: 'ZIP Archive', extensions: ['zip'] }]
        : [{ name: 'Markdown', extensions: ['md', 'markdown'] }];
    case 'project_zip':
      return [{ name: 'ZIP Archive', extensions: ['zip'] }];
  }
}

function pathToFileUrl(path: string): string {
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(path)) return path;
  const normalized = path.replace(/\\/g, '/');
  const prefixed = normalized.startsWith('/') ? normalized : `/${normalized}`;
  return `file://${encodeURI(prefixed)}`;
}

function openPrintDialog(frame: HTMLIFrameElement | null | undefined): void {
  try {
    const frameWindow = frame?.contentWindow;
    if (frameWindow && typeof frameWindow.print === 'function') {
      frameWindow.focus();
      frameWindow.print();
      return;
    }
  } catch {
    // Sandboxed/cross-origin frames (or jsdom) may reject print access.
  }
  try {
    if (typeof window !== 'undefined' && typeof window.print === 'function') {
      window.print();
    }
  } catch {
    // Best-effort only; environments without print support degrade silently.
  }
}

interface PrintFallbackOverlayProps {
  path: string;
  warnings: string[];
  iframeRef: RefObject<HTMLIFrameElement>;
  onPrint: () => void;
  onClose: () => void;
}

function PrintFallbackOverlay({
  path,
  warnings,
  iframeRef,
  onPrint,
  onClose,
}: PrintFallbackOverlayProps) {
  const { t } = useI18n();
  return (
    <div
      className="pyr-print-overlay"
      role="dialog"
      aria-modal="true"
      aria-label={t('export.printTitle')}
      data-testid="pdf-print-fallback"
    >
      <div className="pyr-print-overlay__panel">
        <div className="pyr-print-overlay__header">
          <div className="pyr-print-overlay__heading">
            <h2 className="pyr-print-overlay__title">{t('export.printTitle')}</h2>
            <p className="pyr-print-overlay__path">{path}</p>
          </div>
          <div className="pyr-print-overlay__actions">
            <Button
              variant="secondary"
              leftIcon={<Printer size={14} strokeWidth={1.6} />}
              onClick={onPrint}
            >
              {t('export.print')}
            </Button>
            <Button variant="ghost" onClick={onClose}>
              {t('common.close')}
            </Button>
          </div>
        </div>
        {warnings.length > 0 ? (
          <div className="pyr-modal-warning" role="alert">
            {warnings.join(' ')}
          </div>
        ) : null}
        <p className="pyr-export__hint">{t('export.printHint')}</p>
        <iframe
          ref={iframeRef}
          className="pyr-print-overlay__frame"
          title="Print-ready export preview"
          src={pathToFileUrl(path)}
        />
      </div>
    </div>
  );
}

export function ExportModal() {
  const { t } = useI18n();
  const open = useUiStore((s) => s.exportModalOpen);
  const closeModal = useUiStore((s) => s.closeExportModal);
  const activeProject = useWorkspaceStore((s) => s.activeProject);
  const activeDocument = useDocumentStore((s) => s.activeDocument);
  const activeDocPath = useDocumentStore((s) => s.path);

  const [format, setFormat] = useState<ExportFormat>('pdf');
  const [pdf, setPdf] = useState<PdfLayoutOptions>({ ...DEFAULT_PDF });
  const [html, setHtml] = useState<HtmlExportOptions>({ ...DEFAULT_HTML });
  const [markdown, setMarkdown] = useState<MarkdownExportOptions>({ ...DEFAULT_MARKDOWN });
  const [projectZip, setProjectZip] = useState<ProjectZipOptions>({ ...DEFAULT_PROJECT_ZIP });
  const [outputPath, setOutputPath] = useState('');
  const [pathTouched, setPathTouched] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ExportResult | null>(null);
  const [fallbackPath, setFallbackPath] = useState<string | null>(null);
  const [browseHint, setBrowseHint] = useState<string | null>(null);

  const iframeRef = useRef<HTMLIFrameElement>(null);
  const autoPrintedRef = useRef(false);

  const docPath = activeDocPath ?? activeDocument?.path ?? null;
  const suggestedPath = suggestOutputPath(format, activeProject, docPath, markdown);
  const canChooseFolder =
    (format === 'markdown' && markdown.bundleAssets) ||
    (format === 'html' && !html.selfContained);

  // Reset transient state whenever the modal is opened.
  useEffect(() => {
    if (!open) return;
    setError(null);
    setResult(null);
    setFallbackPath(null);
    setBusy(false);
    setBrowseHint(null);
    setPathTouched(false);
    autoPrintedRef.current = false;
    setOutputPath(suggestOutputPath(format, activeProject, docPath, markdown));
    // Intentionally reset only on open; edits while open are preserved.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  // Keep the suggested path in sync while the user has not typed a custom path.
  useEffect(() => {
    if (!open || pathTouched) return;
    setOutputPath(suggestOutputPath(format, activeProject, docPath, markdown));
  }, [open, pathTouched, format, markdown, activeProject, docPath]);

  // Best-effort automatic print dialog in the desktop runtime after fallback.
  useEffect(() => {
    if (!fallbackPath || autoPrintedRef.current) return;
    autoPrintedRef.current = true;
    if (!isTauriRuntime()) return;
    const timer = setTimeout(() => {
      openPrintDialog(iframeRef.current);
    }, 150);
    return () => clearTimeout(timer);
  }, [fallbackPath]);

  const handleClose = () => {
    if (busy) return;
    setFallbackPath(null);
    closeModal();
  };

  const handleExport = async () => {
    if (busy) return;
    setError(null);
    setResult(null);
    setFallbackPath(null);
    setBrowseHint(null);

    if (!activeProject) {
      setError(t('export.openProjectError'));
      return;
    }

    const targetPath = outputPath.trim();
    if (!targetPath) {
      setError(t('export.choosePathError'));
      return;
    }

    if (format !== 'project_zip' && !docPath) {
      setError(t('export.openDocError'));
      return;
    }

    setBusy(true);
    try {
      // Mandatory flush: never export stale content while edits are pending.
      const flushed = await useDocumentStore.getState().flushActiveDocument();
      if (!flushed) {
        setError(t('export.flushError'));
        setBusy(false);
        return;
      }

      const docState = useDocumentStore.getState();
      const flushedDocPath = docState.activeDocument
        ? docState.path ?? docState.activeDocument.path
        : docPath ?? undefined;

      if (format !== 'project_zip' && !flushedDocPath) {
        setError(t('export.openDocError'));
        setBusy(false);
        return;
      }

      const request: ExportRequest = {
        projectId: activeProject.id,
        format,
        outputPath: targetPath,
      };
      if (format !== 'project_zip' && flushedDocPath) {
        request.docPath = flushedDocPath;
      }
      if (format === 'pdf') {
        request.pdf = {
          paperSize: pdf.paperSize,
          orientation: pdf.orientation,
          marginTopMm: clampMargin(pdf.marginTopMm),
          marginRightMm: clampMargin(pdf.marginRightMm),
          marginBottomMm: clampMargin(pdf.marginBottomMm),
          marginLeftMm: clampMargin(pdf.marginLeftMm),
          includeHeaderFooter: pdf.includeHeaderFooter,
        };
      } else if (format === 'html') {
        request.html = { ...html };
      } else if (format === 'markdown') {
        request.markdown = { ...markdown };
      } else {
        request.projectZip = { ...projectZip };
      }

      const exported = await getTransport().exportArtifact(request);
      setResult(exported);
      setFallbackPath(exported.fallbackPrintHtmlPath ?? null);

      const summary = tGlobal('export.toast', {
        format: FORMAT_LABELS[exported.format],
        path: exported.outputPath,
        bytes: exported.bytesWritten,
      });
      const warningSuffix =
        exported.warnings.length > 0
          ? ` ${
              exported.warnings.length === 1
                ? tGlobal('export.warningOne', { count: exported.warnings.length })
                : tGlobal('export.warningMany', { count: exported.warnings.length })
            }`
          : '';
      useToastStore
        .getState()
        .showToast(
          `${summary}${warningSuffix}`,
          exported.fallbackPrintHtmlPath || exported.warnings.length > 0 ? 'warning' : 'success',
        );
    } catch (err) {
      const message = errorMessage(err);
      setError(message);
      useToastStore.getState().showToast(message, 'error');
    } finally {
      setBusy(false);
    }
  };

  const browseFile = async () => {
    setBrowseHint(null);
    const selected = await pickSavePath(t('export.pickDest'), {
      defaultPath: outputPath.trim() || suggestedPath,
      filters: filtersFor(format, markdown),
    });
    if (selected) {
      setOutputPath(selected);
      setPathTouched(true);
    } else if (!isTauriRuntime()) {
      setBrowseHint(t('export.browseFileHint'));
    }
  };

  const browseFolder = async () => {
    setBrowseHint(null);
    const selected = await pickDirectory(t('export.pickFolder'));
    if (selected) {
      setOutputPath(selected);
      setPathTouched(true);
    } else if (!isTauriRuntime()) {
      setBrowseHint(t('export.browseFolderHint'));
    }
  };

  const updatePdf = <K extends keyof PdfLayoutOptions>(key: K, value: PdfLayoutOptions[K]) => {
    setPdf((prev) => ({ ...prev, [key]: value }));
  };

  const marginChange =
    (key: keyof Pick<PdfLayoutOptions, 'marginTopMm' | 'marginRightMm' | 'marginBottomMm' | 'marginLeftMm'>) =>
    (event: ChangeEvent<HTMLInputElement>) => {
      updatePdf(key, parseMargin(event.target.value));
    };

  return (
    <>
      <Modal
        open={open}
        onClose={handleClose}
        title={t('export.title')}
        size="lg"
        dismissible={!busy}
        footer={
          <>
            <Button variant="ghost" onClick={handleClose} disabled={busy}>
              {t('common.cancel')}
            </Button>
            <Button
              variant="primary"
              leftIcon={<Download size={14} strokeWidth={1.6} />}
              disabled={busy || !activeProject}
              onClick={() => void handleExport()}
            >
              {busy ? t('export.exporting') : t('export.exportButton')}
            </Button>
          </>
        }
      >
        <div className="pyr-export">
          <Tabs
            items={FORMAT_TABS}
            value={format}
            onChange={(id) => setFormat(id as ExportFormat)}
            ariaLabel={t('export.formatAria')}
          />

          {!activeProject ? (
            <p className="pyr-modal-warning">{t('export.openProjectError')}</p>
          ) : format === 'project_zip' ? (
            <p className="pyr-modal-text">
              {t('export.zipIntro')} <code>{activeProject.rootPath}</code>.
            </p>
          ) : !docPath ? (
            <p className="pyr-modal-warning">
              {t('export.openDocFor', { format: FORMAT_LABELS[format] })}
            </p>
          ) : (
            <p className="pyr-modal-text">
              {t('export.currentDoc')} <code>{docPath}</code>
            </p>
          )}

          <div className="pyr-export__options" data-testid={`export-options-${format}`}>
            {format === 'pdf' ? (
              <>
                <div className="pyr-export__row">
                  <div className="pyr-field">
                    <label className="pyr-field__label" htmlFor="export-pdf-paper">
                      {t('export.pdf.paperSize')}
                    </label>
                    <Select
                      id="export-pdf-paper"
                      value={pdf.paperSize}
                      onChange={(event) =>
                        updatePdf('paperSize', event.target.value as PaperSize)
                      }
                    >
                      <option value="A4">A4</option>
                      <option value="A5">A5</option>
                      <option value="Letter">Letter</option>
                      <option value="Legal">Legal</option>
                    </Select>
                  </div>
                  <div className="pyr-field">
                    <label className="pyr-field__label" htmlFor="export-pdf-orientation">
                      {t('export.pdf.orientation')}
                    </label>
                    <Select
                      id="export-pdf-orientation"
                      value={pdf.orientation}
                      onChange={(event) =>
                        updatePdf('orientation', event.target.value as PageOrientation)
                      }
                    >
                      <option value="portrait">{t('export.pdf.portrait')}</option>
                      <option value="landscape">{t('export.pdf.landscape')}</option>
                    </Select>
                  </div>
                </div>

                <fieldset className="pyr-export__fieldset">
                  <legend className="pyr-field__label">{t('export.pdf.margins')}</legend>
                  <div className="pyr-export__margins">
                    <div className="pyr-field">
                      <label className="pyr-field__label" htmlFor="export-pdf-margin-top">
                        {t('export.pdf.marginTop')}
                      </label>
                      <Input
                        id="export-pdf-margin-top"
                        type="number"
                        min={0}
                        max={200}
                        value={pdf.marginTopMm}
                        onChange={marginChange('marginTopMm')}
                      />
                    </div>
                    <div className="pyr-field">
                      <label className="pyr-field__label" htmlFor="export-pdf-margin-right">
                        {t('export.pdf.marginRight')}
                      </label>
                      <Input
                        id="export-pdf-margin-right"
                        type="number"
                        min={0}
                        max={200}
                        value={pdf.marginRightMm}
                        onChange={marginChange('marginRightMm')}
                      />
                    </div>
                    <div className="pyr-field">
                      <label className="pyr-field__label" htmlFor="export-pdf-margin-bottom">
                        {t('export.pdf.marginBottom')}
                      </label>
                      <Input
                        id="export-pdf-margin-bottom"
                        type="number"
                        min={0}
                        max={200}
                        value={pdf.marginBottomMm}
                        onChange={marginChange('marginBottomMm')}
                      />
                    </div>
                    <div className="pyr-field">
                      <label className="pyr-field__label" htmlFor="export-pdf-margin-left">
                        {t('export.pdf.marginLeft')}
                      </label>
                      <Input
                        id="export-pdf-margin-left"
                        type="number"
                        min={0}
                        max={200}
                        value={pdf.marginLeftMm}
                        onChange={marginChange('marginLeftMm')}
                      />
                    </div>
                  </div>
                </fieldset>

                <label className="pyr-checkbox-row" htmlFor="export-pdf-header-footer">
                  <input
                    id="export-pdf-header-footer"
                    type="checkbox"
                    checked={pdf.includeHeaderFooter}
                    onChange={(event) =>
                      updatePdf('includeHeaderFooter', event.target.checked)
                    }
                  />
                  {t('export.pdf.headerFooterLabel')}
                </label>
              </>
            ) : null}

            {format === 'html' ? (
              <>
                <fieldset className="pyr-export__fieldset">
                  <legend className="pyr-field__label">{t('export.html.mode')}</legend>
                  <label className="pyr-checkbox-row">
                    <input
                      type="radio"
                      name="export-html-mode"
                      value="self-contained"
                      checked={html.selfContained}
                      onChange={() => setHtml((prev) => ({ ...prev, selfContained: true }))}
                    />
                    {t('export.html.selfContained')}
                  </label>
                  <label className="pyr-checkbox-row">
                    <input
                      type="radio"
                      name="export-html-mode"
                      value="asset-linked"
                      checked={!html.selfContained}
                      onChange={() => setHtml((prev) => ({ ...prev, selfContained: false }))}
                    />
                    {t('export.html.assetLinked')}
                  </label>
                </fieldset>
                <label className="pyr-checkbox-row">
                  <input
                    type="checkbox"
                    checked={html.includeToc}
                    onChange={(event) =>
                      setHtml((prev) => ({ ...prev, includeToc: event.target.checked }))
                    }
                  />
                  {t('export.html.includeToc')}
                </label>
              </>
            ) : null}

            {format === 'markdown' ? (
              <>
                <label className="pyr-checkbox-row">
                  <input
                    type="checkbox"
                    checked={markdown.bundleAssets}
                    onChange={(event) =>
                      setMarkdown((prev) => ({ ...prev, bundleAssets: event.target.checked }))
                    }
                  />
                  {t('export.markdown.bundleAssets')}
                </label>
                <label className="pyr-checkbox-row">
                  <input
                    type="checkbox"
                    checked={markdown.convertWikilinks}
                    onChange={(event) =>
                      setMarkdown((prev) => ({
                        ...prev,
                        convertWikilinks: event.target.checked,
                      }))
                    }
                  />
                  {t('export.markdown.convertWikilinks')}
                </label>
                <p className="pyr-export__hint">{t('export.markdown.hint')}</p>
              </>
            ) : null}

            {format === 'project_zip' ? (
              <>
                <label className="pyr-checkbox-row">
                  <input
                    type="checkbox"
                    checked={projectZip.includeVersionHistory}
                    onChange={(event) =>
                      setProjectZip((prev) => ({
                        ...prev,
                        includeVersionHistory: event.target.checked,
                      }))
                    }
                  />
                  {t('export.zip.includeVersions')}
                </label>
                <label className="pyr-checkbox-row">
                  <input
                    type="checkbox"
                    checked={projectZip.includeGitFolder}
                    onChange={(event) =>
                      setProjectZip((prev) => ({
                        ...prev,
                        includeGitFolder: event.target.checked,
                      }))
                    }
                  />
                  {t('export.zip.includeGit')}
                </label>
              </>
            ) : null}
          </div>

          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="export-output-path">
              {t('export.outputPath')}
            </label>
            <div className="pyr-input-row">
              <Input
                id="export-output-path"
                value={outputPath}
                placeholder={suggestedPath}
                disabled={busy}
                onChange={(event) => {
                  setOutputPath(event.target.value);
                  setPathTouched(true);
                }}
              />
              <Button variant="secondary" onClick={() => void browseFile()} disabled={busy}>
                {t('export.saveFile')}
              </Button>
              {canChooseFolder ? (
                <Button
                  variant="secondary"
                  leftIcon={<FolderOpen size={14} strokeWidth={1.6} />}
                  onClick={() => void browseFolder()}
                  disabled={busy}
                >
                  {t('export.chooseFolder')}
                </Button>
              ) : null}
            </div>
            <span className="pyr-field__hint">
              {t('export.suggestedExt', { ext: extensionFor(format, markdown) })}
            </span>
            {browseHint ? <span className="pyr-field__hint">{browseHint}</span> : null}
          </div>

          {error ? (
            <p className="pyr-field__error" role="alert">
              {error}
            </p>
          ) : null}

          {result ? (
            <div className="pyr-export__result" role="status" data-testid="export-result">
              <div className="pyr-export__result-title">
                {result.fallbackPrintHtmlPath ? t('export.readyToPrint') : t('export.exportComplete')}
              </div>
              <div className="pyr-export__result-path">{result.outputPath}</div>
              <div className="pyr-export__result-meta">
                {t('export.bytesWritten', { count: result.bytesWritten })}
              </div>
              {result.warnings.length > 0 ? (
                <ul className="pyr-export__warnings">
                  {result.warnings.map((warning, index) => (
                    <li key={`${index}-${warning.slice(0, 24)}`}>{warning}</li>
                  ))}
                </ul>
              ) : null}
            </div>
          ) : null}
        </div>
      </Modal>

      {fallbackPath ? (
        <PrintFallbackOverlay
          path={fallbackPath}
          warnings={result?.warnings ?? []}
          iframeRef={iframeRef}
          onPrint={() => openPrintDialog(iframeRef.current)}
          onClose={() => setFallbackPath(null)}
        />
      ) : null}
    </>
  );
}
