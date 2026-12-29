import { useState } from 'react';
import { Category, CategoryGroup, CreateCategoryInput, UpdateCategoryInput } from '../types';
import { categoriesApi } from '../api/categories';
import { useCategories } from '../context/CategoryContext';
import { useConfirmDelete } from '../hooks/useConfirmDelete';
import { CategoryList } from '../components/categories/CategoryList';
import { CategoryForm } from '../components/categories/CategoryForm';
import { GroupForm } from '../components/categories/GroupForm';
import { ConfirmDialog } from '../components/ui/ConfirmDialog';
import { Spinner } from '../components/ui/Spinner';
import { useToast } from '../components/ui/Toast';

export function CategoriesPage() {
  const { categories, groups: allGroups, loading, refresh: load } = useCategories();
  // Only expenses are shown by group, so leave out groups that hold nothing but income (the default Income group).
  const groups = allGroups.filter((g) => {
    const members = categories.filter((c) => c.groupId === g.id);
    return members.length === 0 || members.some((c) => c.type === 'expense');
  });
  const [showForm, setShowForm] = useState(false);
  const [editing, setEditing] = useState<Category | undefined>();
  // null = closed, {} = adding, { group } = renaming.
  const [groupForm, setGroupForm] = useState<{ group?: CategoryGroup } | null>(null);
  const toast = useToast();

  async function handleSave(input: CreateCategoryInput | UpdateCategoryInput) {
    if (editing) {
      await categoriesApi.update(editing.id, input as UpdateCategoryInput);
      toast('Category updated');
    } else {
      await categoriesApi.create(input as CreateCategoryInput);
      toast('Category created');
    }
    await load();
  }

  const deleteFlow = useConfirmDelete<Category>({
    onConfirm: async (category) => {
      try {
        await categoriesApi.delete(category.id);
        await load();
        toast('Category deleted');
      } catch (err) {
        toast(String(err), 'error');
      }
    },
  });

  async function handleSaveGroup(name: string) {
    if (groupForm?.group) {
      await categoriesApi.renameGroup(groupForm.group.id, name);
      toast('Group renamed');
    } else {
      await categoriesApi.createGroup(name);
      toast('Group created');
    }
    await load();
  }

  const deleteGroupFlow = useConfirmDelete<CategoryGroup>({
    onConfirm: async (group) => {
      try {
        await categoriesApi.deleteGroup(group.id);
        await load();
        toast('Group deleted');
      } catch (err) {
        toast(String(err), 'error');
      }
    },
  });

  function openAdd() { setEditing(undefined); setShowForm(true); }
  function openEdit(category: Category) { setEditing(category); setShowForm(true); }
  function closeForm() { setShowForm(false); setEditing(undefined); }

  if (loading) return <div style={{ display: 'flex', justifyContent: 'center', paddingTop: 48 }}><Spinner /></div>;

  return (
    <>
      <CategoryList
        categories={categories}
        groups={groups}
        onAddGroup={() => setGroupForm({})}
        onRenameGroup={(group) => setGroupForm({ group })}
        onDeleteGroup={deleteGroupFlow.request}
        onAdd={openAdd}
        onEdit={openEdit}
        onDelete={deleteFlow.request}
      />
      {showForm && <CategoryForm category={editing} groups={groups} onSave={handleSave} onClose={closeForm} />}
      {groupForm && <GroupForm group={groupForm.group} onSave={handleSaveGroup} onClose={() => setGroupForm(null)} />}
      {deleteGroupFlow.pending && (
        <ConfirmDialog
          title="Delete Group"
          message={`Delete the group "${deleteGroupFlow.pending.name}"? Its categories are kept and move to Ungrouped.`}
          confirmLabel="Delete"
          onConfirm={deleteGroupFlow.confirm}
          onCancel={deleteGroupFlow.cancel}
        />
      )}
      {deleteFlow.pending && (
        <ConfirmDialog
          title="Delete Category"
          message={`Delete "${deleteFlow.pending.name}"? Transactions using it will become uncategorized.`}
          confirmLabel="Delete"
          onConfirm={deleteFlow.confirm}
          onCancel={deleteFlow.cancel}
        />
      )}
    </>
  );
}
