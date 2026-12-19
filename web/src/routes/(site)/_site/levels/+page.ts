import type { PageLoad } from './$types';

export const load: PageLoad = ({ url }) => {
    const rawPage = Number(url.searchParams.get('page') ?? 0);

    return {
        page: Number.isSafeInteger(rawPage) && rawPage >= 0
            ? rawPage
            : 0,
        search: url.searchParams.get('search') ?? ''
    };
};
