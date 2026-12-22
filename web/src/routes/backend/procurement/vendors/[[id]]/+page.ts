export function load({ params }: { params: { id?: string } }) { return { id: params.id ?? '', title: 'Vendors', subtitle: 'Procurement' }; }
