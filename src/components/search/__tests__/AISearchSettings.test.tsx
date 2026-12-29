import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { AISearchSettings } from '../../settings/AISearchSettings';

const mockStatus = vi.fn();
const mockDownload = vi.fn();

vi.mock('../../../api/ai_model', () => ({
  aiModelApi: { status: () => mockStatus(), download: () => mockDownload() },
}));

// No progress or completion events: the download call alone must report the outcome.
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }));

const status = (installed: boolean) => ({
  installed, modelName: 'm', modelPath: null, modelSizeBytes: null, ready: installed, downloading: false,
});

describe('AISearchSettings download', () => {
  it('shows a failed download and lets the user try again', async () => {
    mockStatus.mockResolvedValueOnce(status(false)).mockResolvedValue(status(true));
    mockDownload.mockRejectedValueOnce('connection reset').mockResolvedValue(undefined);
    render(<AISearchSettings />);

    fireEvent.click(screen.getByRole('button', { name: 'Install AI Search' }));
    expect(await screen.findByText('Download failed: connection reset')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Installed')).toBeInTheDocument();
    expect(screen.queryByText(/Download failed/)).not.toBeInTheDocument();
  });
});
