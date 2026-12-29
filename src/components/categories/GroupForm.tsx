import { useState, FormEvent } from 'react';
import { CategoryGroup } from '../../types';
import { Button } from '../ui/Button';
import { Input } from '../ui/Input';
import { Modal } from '../ui/Modal';
import styles from './CategoryForm.module.css';

interface GroupFormProps {
  group?: CategoryGroup;
  onSave: (name: string) => Promise<void>;
  onClose: () => void;
}

export function GroupForm({ group, onSave, onClose }: GroupFormProps) {
  const [name, setName] = useState(group?.name ?? '');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim()) { setError('Group name is required'); return; }
    setSaving(true);
    try {
      await onSave(name.trim());
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Modal title={group ? 'Rename Group' : 'Add Group'} onClose={onClose}>
      <form className={styles.form} onSubmit={handleSubmit}>
        <Input
          label="Group Name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. Bills"
          autoFocus
          error={error || undefined}
          data-testid="group-name-input"
        />

        <div className={styles.footer}>
          <Button variant="ghost" type="button" onClick={onClose}>Cancel</Button>
          <Button type="submit" disabled={saving} data-testid="group-submit-btn">{saving ? 'Saving…' : 'Save'}</Button>
        </div>
      </form>
    </Modal>
  );
}
