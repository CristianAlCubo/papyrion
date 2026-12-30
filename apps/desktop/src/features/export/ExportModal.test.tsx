import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { DocumentPayload, ExportResult, ProjectSummary } from '@papyrion/shared';
import { ExportModal } from './ExportModal';
import { useUiStore } from '../../stores/useUiStore';
import { useWorkspaceStore } from '../../stores/useWorkspaceStore';
import { useDocumentStore } from '../../stores/useDocumentStore';
import { useToastStore } from '../../stores/useToastStore';
import { resetTransport, setTransport } from '../../lib/transport';
import { createMockTransport } from '../../test/mockTransport';
import type { TransportClient } from '../../lib/transport';

const PROJECT: ProjectSummary = {
  id: 'p1',
  name: 'My Project',
  mode: 'local',
  rootPath: '/tmp/MyProject',
  createdAt: '2026-01-01T00:00:00Z',
  lastOpenedAt: '2026-01-02T00:00:00Z',
};

const DOC_PATH = 'Notes/Report.md';

function makeDoc(raw: string): DocumentPayload {
  return {
    projectId: PROJECT.id,
    path: DOC_PATH,
    rawContent: raw,
    bodyContent: '\nBody',
    metadata: { title: 'Report', tags: [], customFields: [] },
    sha256: 'sha-old',
    modifiedAt: '2026-01-02T00:00:00Z',
    sizeBytes: raw.length,
  };
}

function seedStores(options: { withDoc?: boolean; dirty?: boolean } = {}) {
  const { withDoc = true, dirty = false } = options;
  useUiStore.setState({ exportModalOpen: true });
  useWorkspaceStore.setState({
    projects: [PROJECT],
    activeProject: PROJECT,
    tree: [],
    selectedPath: withDoc ? DOC_PATH : null,
  });
  if (withDoc) {
    const saved = '---\ntitle: Report\n---\n\nBody';
    const raw = dirty ? `${saved}\nDraft paragraph` : saved;
    useDocumentStore.setState({
      activeDocument: makeDoc(raw),
      projectId: PROJECT.id,
      path: DOC_PATH,
      rawContent: raw,
      bodyContent: '\nBody',
      metadata: { title: 'Report', tags: [], customFields: [] },
      savedContent: saved,
      savedSha256: 'sha-old',
      saveStatus: dirty ? 'unsaved' : 'saved',
      loading: false,
    });
  }
}

function successResult(overrides: Partial<ExportResult> = {}): ExportResult {
  return {
    outputPath: '/tmp/out/report.pdf',
    format: 'pdf',
    bytesWritten: 2048,
    warnings: [],
    ...overrides,
  };
}

function setOutputPath(path: string) {
  const input = screen.getByLabelText('Output path');
  fireEvent.change(input, { target: { value: path } });
}

function clickExport() {
  fireEvent.click(screen.getByRole('button', { name: /^Export$/ }));
}

describe('ExportModal', () => {
  beforeEach(() => {
    useUiStore.setState({ exportModalOpen: false });
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    useToastStore.getState().clearToast();
    resetTransport();
  });

  afterEach(() => {
    useUiStore.setState({ exportModalOpen: false });
    useWorkspaceStore.getState().reset();
    useDocumentStore.getState().reset();
    useToastStore.getState().clearToast();
    resetTransport();
  });

  it('renders dynamic options for all four format tabs', () => {
    seedStores();
    setTransport(createMockTransport());
    render(<ExportModal />);

    const tabs = screen.getAllByRole('tab');
    expect(tabs.map((tab) => tab.textContent)).toEqual([
      'PDF',
      'HTML',
      'Markdown',
      'Project ZIP',
    ]);

    // PDF options (default tab).
    expect(screen.getByLabelText('Paper size')).toBeInTheDocument();
    expect(screen.getByLabelText('Orientation')).toBeInTheDocument();
    expect(screen.getByLabelText('Margin top (mm)')).toBeInTheDocument();
    expect(screen.getByLabelText('Margin right (mm)')).toBeInTheDocument();
    expect(screen.getByLabelText('Margin bottom (mm)')).toBeInTheDocument();
    expect(screen.getByLabelText('Margin left (mm)')).toBeInTheDocument();
    expect(screen.getByLabelText('Include header and footer')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'HTML' }));
    expect(screen.getByLabelText('Self-contained single file')).toBeInTheDocument();
    expect(screen.getByLabelText('Asset-linked folder')).toBeInTheDocument();
    expect(screen.getByLabelText('Include Table of Contents')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Markdown' }));
    expect(screen.getByLabelText('Bundle local assets')).toBeInTheDocument();
    expect(
      screen.getByLabelText('Convert [[wikilinks]] to standard Markdown links'),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole('tab', { name: 'Project ZIP' }));
    expect(screen.getByLabelText('Include Version History')).toBeInTheDocument();
    expect(screen.getByLabelText('Include .git folder')).toBeInTheDocument();
  });

  it('flushes the active document before exporting PDF and displays success output', async () => {
    seedStores({ dirty: true });
    const callOrder: string[] = [];
    const writeDocument = vi.fn(async () => {
      callOrder.push('write_document');
      return {
        path: DOC_PATH,
        sha256: 'sha-new',
        modifiedAt: '2026-01-03T00:00:00Z',
        sizeBytes: 42,
        autoSnapshotCreated: false,
      };
    });
    const clearRecoveryJournal = vi.fn(async () => undefined);
    const exportArtifact = vi.fn(async () => {
      callOrder.push('export_artifact');
      return successResult({
        warnings: ['Missing local asset referenced from Notes/Report.md: ./Assets/missing.png'],
        bytesWritten: 2048,
      });
    });
    setTransport(
      createMockTransport({
        writeDocument,
        clearRecoveryJournal,
        exportArtifact,
      }),
    );
    const flushSpy = vi.spyOn(useDocumentStore.getState(), 'flushActiveDocument');

    render(<ExportModal />);
    setOutputPath('/tmp/out/report.pdf');

    fireEvent.change(screen.getByLabelText('Paper size'), { target: { value: 'Letter' } });
    fireEvent.change(screen.getByLabelText('Orientation'), { target: { value: 'landscape' } });
    fireEvent.change(screen.getByLabelText('Margin top (mm)'), { target: { value: '30' } });
    fireEvent.change(screen.getByLabelText('Margin right (mm)'), { target: { value: '15' } });
    fireEvent.change(screen.getByLabelText('Margin bottom (mm)'), { target: { value: '30' } });
    fireEvent.change(screen.getByLabelText('Margin left (mm)'), { target: { value: '15' } });
    fireEvent.click(screen.getByLabelText('Include header and footer'));

    clickExport();

    await waitFor(() => expect(exportArtifact).toHaveBeenCalledTimes(1));
    expect(flushSpy).toHaveBeenCalled();
    expect(callOrder).toEqual(['write_document', 'export_artifact']);
    expect(exportArtifact).toHaveBeenCalledWith({
      projectId: 'p1',
      docPath: DOC_PATH,
      format: 'pdf',
      outputPath: '/tmp/out/report.pdf',
      pdf: {
        paperSize: 'Letter',
        orientation: 'landscape',
        marginTopMm: 30,
        marginRightMm: 15,
        marginBottomMm: 30,
        marginLeftMm: 15,
        includeHeaderFooter: true,
      },
    });

    const resultBox = await screen.findByTestId('export-result');
    expect(within(resultBox).getByText('/tmp/out/report.pdf')).toBeInTheDocument();
    expect(within(resultBox).getByText(/bytes written/)).toBeInTheDocument();
    expect(within(resultBox).getByText(/Missing local asset/)).toBeInTheDocument();

    const toast = useToastStore.getState().toast;
    expect(toast?.message).toContain('/tmp/out/report.pdf');
    expect(toast?.message).toContain('2048 bytes written');
    expect(toast?.tone).toBe('warning');
  });

  it('builds correct requests for HTML and Markdown and omits docPath for Project ZIP', async () => {
    seedStores();
    const exportArtifact = vi.fn(
      async (request: Parameters<TransportClient['exportArtifact']>[0]): Promise<ExportResult> => ({
        outputPath: request.outputPath,
        format: request.format,
        bytesWritten: 100,
        warnings: [],
      }),
    );
    setTransport(createMockTransport({ exportArtifact }));

    const first = render(<ExportModal />);
    fireEvent.click(screen.getByRole('tab', { name: 'HTML' }));
    fireEvent.click(screen.getByLabelText('Asset-linked folder'));
    fireEvent.click(screen.getByLabelText('Include Table of Contents'));
    setOutputPath('/tmp/out/report.html');
    clickExport();

    await waitFor(() => expect(exportArtifact).toHaveBeenCalledTimes(1));
    expect(exportArtifact).toHaveBeenLastCalledWith({
      projectId: 'p1',
      docPath: DOC_PATH,
      format: 'html',
      outputPath: '/tmp/out/report.html',
      html: { selfContained: false, includeToc: true },
    });
    first.unmount();

    seedStores();
    const second = render(<ExportModal />);
    fireEvent.click(screen.getByRole('tab', { name: 'Markdown' }));
    fireEvent.click(screen.getByLabelText('Bundle local assets'));
    fireEvent.click(
      screen.getByLabelText('Convert [[wikilinks]] to standard Markdown links'),
    );
    setOutputPath('/tmp/out/report.zip');
    clickExport();

    await waitFor(() => expect(exportArtifact).toHaveBeenCalledTimes(2));
    expect(exportArtifact).toHaveBeenLastCalledWith({
      projectId: 'p1',
      docPath: DOC_PATH,
      format: 'markdown',
      outputPath: '/tmp/out/report.zip',
      markdown: { bundleAssets: true, convertWikilinks: true },
    });
    second.unmount();

    // Project ZIP does not require an open document and omits docPath.
    seedStores({ withDoc: false });
    render(<ExportModal />);
    fireEvent.click(screen.getByRole('tab', { name: 'Project ZIP' }));
    fireEvent.click(screen.getByLabelText('Include Version History'));
    fireEvent.click(screen.getByLabelText('Include .git folder'));
    setOutputPath('/tmp/out/project.zip');
    clickExport();

    await waitFor(() => expect(exportArtifact).toHaveBeenCalledTimes(3));
    const zipRequest = exportArtifact.mock.calls[2]?.[0];
    expect(zipRequest).toEqual({
      projectId: 'p1',
      format: 'project_zip',
      outputPath: '/tmp/out/project.zip',
      projectZip: { includeGitFolder: true, includeVersionHistory: true },
    });
    expect(zipRequest && 'docPath' in zipRequest).toBe(false);
  });

  it('handles PDF fallback print HTML without crashing', async () => {
    seedStores();
    const fallbackPath = '/tmp/out/report.pdf.print.html';
    const exportArtifact = vi.fn(async () =>
      successResult({
        bytesWritten: 512,
        warnings: [
          `Headless PDF browser not found. Ready-to-print HTML was written to ${fallbackPath}`,
        ],
        fallbackPrintHtmlPath: fallbackPath,
      }),
    );
    setTransport(createMockTransport({ exportArtifact }));

    render(<ExportModal />);
    setOutputPath('/tmp/out/report.pdf');
    clickExport();

    const overlay = await screen.findByTestId('pdf-print-fallback');
    expect(within(overlay).getByText('Print to PDF')).toBeInTheDocument();
    expect(within(overlay).getByText(fallbackPath)).toBeInTheDocument();
    expect(within(overlay).getByText(/Headless PDF browser not found/)).toBeInTheDocument();
    expect(within(overlay).getByTitle('Print-ready export preview')).toHaveAttribute(
      'src',
      'file:///tmp/out/report.pdf.print.html',
    );

    const printSpy = vi.spyOn(window, 'print').mockImplementation(() => undefined);
    expect(() => {
      fireEvent.click(within(overlay).getByRole('button', { name: /Print/i }));
    }).not.toThrow();
    // Print button is best-effort; ensure it is still safe when window.print is absent.
    printSpy.mockRestore();

    fireEvent.click(within(overlay).getByRole('button', { name: 'Close' }));
    expect(screen.queryByTestId('pdf-print-fallback')).not.toBeInTheDocument();
  });

  it('shows an error without closing when the export fails', async () => {
    seedStores();
    const exportArtifact = vi.fn(async () => {
      throw { code: 'EXPORT_ERROR', message: 'disk is full', retryable: false };
    });
    setTransport(createMockTransport({ exportArtifact }));

    render(<ExportModal />);
    setOutputPath('/tmp/out/report.pdf');
    clickExport();

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('disk is full');
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^Export$/ })).toBeInTheDocument();
    expect(useToastStore.getState().toast?.tone).toBe('error');
  });
});
