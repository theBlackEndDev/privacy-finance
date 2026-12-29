import { Category, CategoryGroup } from '../../types';
import { Button } from '../ui/Button';
import { EmptyState } from '../ui/EmptyState';
import { CategoryCard } from './CategoryCard';
import { CategoryRow } from './CategoryRow';
import { useLocalStorage } from '../../hooks/useLocalStorage';
import { cx } from '../../utils/classNames';
import styles from './CategoryList.module.css';

type ViewMode = 'list' | 'grid';

interface CategoryListProps {
  categories: Category[];
  groups: CategoryGroup[];
  onAddGroup: () => void;
  onRenameGroup: (group: CategoryGroup) => void;
  onDeleteGroup: (group: CategoryGroup) => void;
  onAdd: () => void;
  onEdit: (category: Category) => void;
  onDelete: (category: Category) => void;
}

export function CategoryList({
  categories, groups, onAddGroup, onRenameGroup, onDeleteGroup, onAdd, onEdit, onDelete,
}: CategoryListProps) {
  const [viewMode, setViewMode] = useLocalStorage<ViewMode>('pf-category-view', 'list');

  const income = categories.filter((c) => c.type === 'income' && !c.isArchived);
  const expense = categories.filter((c) => c.type === 'expense' && !c.isArchived);

  const ungrouped = expense.filter((c) => !groups.some((g) => g.id === c.groupId));

  function renderCategories(items: Category[]) {
    if (viewMode === 'grid') {
      return (
        <div className={styles.grid}>
          {items.map((c) => <CategoryCard key={c.id} category={c} onEdit={onEdit} onDelete={onDelete} />)}
        </div>
      );
    }
    return (
      <div className={styles.list}>
        {items.map((c) => <CategoryRow key={c.id} category={c} onEdit={onEdit} onDelete={onDelete} />)}
      </div>
    );
  }

  return (
    <div>
      <div className={styles.header}>
        <div className={styles.headerLeft}>
          <span className={styles.title}>Categories</span>
          <div className={styles.toggleGroup}>
            <button
              className={cx(styles.toggleBtn, viewMode === 'list' && styles.toggleBtnActive)}
              onClick={() => setViewMode('list')}
              aria-label="List view"
              title="List view"
            >
              ☰
            </button>
            <button
              className={cx(styles.toggleBtn, viewMode === 'grid' && styles.toggleBtnActive)}
              onClick={() => setViewMode('grid')}
              aria-label="Grid view"
              title="Grid view"
            >
              ▦
            </button>
          </div>
        </div>
        <div className={styles.headerActions}>
          <Button variant="ghost" onClick={onAddGroup} size="sm" data-testid="create-group-btn">+ Add Group</Button>
          <Button onClick={onAdd} size="sm" data-testid="create-category-btn">+ Add Category</Button>
        </div>
      </div>

      {categories.length === 0 && groups.length === 0 ? (
        <EmptyState title="No categories yet" action={<Button onClick={onAdd}>Add Category</Button>} />
      ) : (
        <>
          {income.length > 0 && (
            <div className={styles.section}>
              <div className={styles.sectionTitle}>Income</div>
              {renderCategories(income)}
            </div>
          )}
          {(expense.length > 0 || groups.length > 0) && (
            <div className={styles.section}>
              <div className={styles.sectionTitle}>Expense</div>
              {groups.map((g) => {
                const items = expense.filter((c) => c.groupId === g.id);
                return (
                  <div key={g.id} className={styles.group}>
                    <div className={styles.groupHeader} data-testid={`group-heading-${g.id}`}>
                      <h3 className={styles.groupName}>{g.name}</h3>
                      <Button variant="ghost" size="sm" onClick={() => onRenameGroup(g)} aria-label={`Rename group ${g.name}`}>Rename</Button>
                      <Button variant="danger" size="sm" onClick={() => onDeleteGroup(g)} aria-label={`Delete group ${g.name}`}>Delete</Button>
                    </div>
                    {items.length > 0
                      ? renderCategories(items)
                      : <div className={styles.groupEmpty}>No expense categories in this group</div>}
                  </div>
                );
              })}
              {/* Without any group there is nothing to set these apart from, as in Budgets. */}
              {groups.length === 0 ? renderCategories(ungrouped) : ungrouped.length > 0 && (
                <div className={styles.group}>
                  <div className={styles.groupHeader} data-testid="group-heading-ungrouped">
                    <h3 className={styles.groupName}>Ungrouped</h3>
                  </div>
                  {renderCategories(ungrouped)}
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}
