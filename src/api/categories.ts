import { invoke } from './invoke';
import { Category, CategoryGroup, CreateCategoryInput, UpdateCategoryInput } from '../types';

export const categoriesApi = {
  getAll: () => invoke<Category[]>('get_categories', {}, []),
  create: (input: CreateCategoryInput) => invoke<Category>('create_category', { input }),
  update: (id: string, input: UpdateCategoryInput) => invoke<Category>('update_category', { id, input }),
  delete: (id: string) => invoke<void>('delete_category', { id }),
  getGroups: () => invoke<CategoryGroup[]>('get_category_groups', {}, []),
  createGroup: (name: string) => invoke<CategoryGroup>('create_category_group', { name }),
  renameGroup: (id: string, name: string) => invoke<CategoryGroup>('rename_category_group', { id, name }),
  deleteGroup: (id: string) => invoke<void>('delete_category_group', { id }),
};
