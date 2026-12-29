import { useState, FormEvent } from 'react';
import { Category, CategoryGroup, CreateCategoryInput, UpdateCategoryInput } from '../../types';
import { Button } from '../ui/Button';
import { Input } from '../ui/Input';
import { Modal } from '../ui/Modal';
import { ColorPicker } from '../ui/ColorPicker';
import styles from './CategoryForm.module.css';

// Group ids are UUIDs, so this cannot be one.
const NEW_GROUP = 'new';

interface CategoryFormProps {
  category?: Category;
  groups?: CategoryGroup[];
  onSave: (input: CreateCategoryInput | UpdateCategoryInput) => Promise<void>;
  onClose: () => void;
}

export function CategoryForm({ category, groups = [], onSave, onClose }: CategoryFormProps) {
  const [name, setName] = useState(category?.name ?? '');
  const [type, setType] = useState<'income' | 'expense'>(category?.type ?? 'expense');
  const [color, setColor] = useState(category?.color ?? '#0d9488');
  const [group, setGroup] = useState(category?.groupId ?? '');
  const [newGroupName, setNewGroupName] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim()) { setError('Name is required'); return; }
    if (type === 'expense' && group === NEW_GROUP && !newGroupName.trim()) { setError('Group name is required'); return; }
    setSaving(true);
    try {
      const grouping = type !== 'expense' ? {}
        : group === NEW_GROUP ? { newGroupName: newGroupName.trim() }
        : { groupId: group || null };
      await onSave({ name: name.trim(), type, color, ...grouping });
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Modal title={category ? 'Edit Category' : 'Add Category'} onClose={onClose}>
      <form className={styles.form} onSubmit={handleSubmit}>
        <Input
          label="Category Name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="e.g. Groceries"
          autoFocus
          error={error && !name.trim() ? error : undefined}
          data-testid="cat-name-input"
        />

        <div>
          <label htmlFor="cat-type" className={styles.selectLabel}>Type</label>
          <select id="cat-type" className={styles.select} value={type} data-testid="cat-type-select" onChange={(e) => setType(e.target.value as 'income' | 'expense')}>
            <option value="expense">Expense</option>
            <option value="income">Income</option>
          </select>
        </div>

        {type === 'expense' && (
          <div>
            <label htmlFor="cat-group" className={styles.selectLabel}>Group</label>
            <select id="cat-group" className={styles.select} value={group} data-testid="cat-group-select" onChange={(e) => setGroup(e.target.value)}>
              <option value="">No group</option>
              {groups.map((g) => <option key={g.id} value={g.id}>{g.name}</option>)}
              <option value={NEW_GROUP}>+ New group…</option>
            </select>
          </div>
        )}

        {type === 'expense' && group === NEW_GROUP && (
          <Input
            label="New group name"
            value={newGroupName}
            onChange={(e) => setNewGroupName(e.target.value)}
            data-testid="cat-new-group-input"
          />
        )}

        <div data-testid="cat-color-picker">
          <ColorPicker label="Color" value={color} onChange={setColor} />
        </div>

        {error && name.trim() && <p style={{ color: 'var(--color-expense)', fontSize: 13 }}>{error}</p>}

        <div className={styles.footer}>
          <Button variant="ghost" type="button" onClick={onClose}>Cancel</Button>
          <Button type="submit" disabled={saving} data-testid="cat-submit-btn">{saving ? 'Saving…' : 'Save'}</Button>
        </div>
      </form>
    </Modal>
  );
}
