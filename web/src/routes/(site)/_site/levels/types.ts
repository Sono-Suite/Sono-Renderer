export type SonolusLevel = {
	name: string;
	title: string;
	artists: string;
	author: string;
	rating: number;
	cover: {
		url: string;
	};
	engine: {
		title: string;
	};
};

export type LevelListResponse = {
	pageCount: number;
	items: SonolusLevel[];
};