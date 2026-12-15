import { QueryClient } from '@tanstack/vue-query';

export const queries = new QueryClient({
  defaultOptions: {
    queries: { staleTime: 30000, gcTime: 120000, retry: false, refetchOnWindowFocus: false }
  }
});
