import { invoke } from './invoke';
import { BackupInfo } from '../types';

export const backupApi = {
  createBackup: (path: string) =>
    invoke<void>('create_backup', { path }),
  restoreBackup: (path: string, password?: string) =>
    invoke<void>('restore_backup', { path, password }),
  getBackupInfo: (path: string, password?: string) =>
    invoke<BackupInfo>('get_backup_info', { path, password }),
};
