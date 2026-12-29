import { createContext, useContext, useState, useEffect, useCallback, ReactNode } from 'react';
import { Category, CategoryGroup } from '../types';
import { categoriesApi } from '../api/categories';

interface CategoryContextValue {
  categories: Category[];
  groups: CategoryGroup[];
  loading: boolean;
  refresh: () => Promise<void>;
}

const CategoryContext = createContext<CategoryContextValue | null>(null);

export function CategoryProvider({ children }: { children: ReactNode }) {
  const [categories, setCategories] = useState<Category[]>([]);
  const [groups, setGroups] = useState<CategoryGroup[]>([]);
  const [loading, setLoading] = useState(true);

  const refresh = useCallback(async () => {
    try {
      const [data, groupData] = await Promise.all([categoriesApi.getAll(), categoriesApi.getGroups()]);
      setCategories(data);
      setGroups(groupData);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { refresh(); }, [refresh]);

  return (
    <CategoryContext.Provider value={{ categories, groups, loading, refresh }}>
      {children}
    </CategoryContext.Provider>
  );
}

export function useCategories() {
  const ctx = useContext(CategoryContext);
  if (!ctx) throw new Error('useCategories must be used within CategoryProvider');
  return ctx;
}
