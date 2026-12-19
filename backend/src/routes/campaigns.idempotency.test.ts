import { describe, it, expect, vi, beforeEach, type Mock } from 'vitest';
import request from 'supertest';
import app from '../app';
import prisma from '../db/prisma';
import { generateTestToken } from '../test-utils';

// #1434: POST /campaigns honours the Idempotency-Key header.
describe('POST /api/campaigns idempotency', () => {
    const advertiser = 'GD7V7Z5K64I6U6I7U6I7U6I7U6I7U6I7U6I7U6I7U6I7U6I7U6I7';
    const token = generateTestToken(advertiser);
    const body = { title: 'Spring', contentId: 'c-1', budgetStroops: 1000, dailyBudgetStroops: 100 };
    const original = { id: 'camp-uuid', campaignId: BigInt(1), title: 'Spring', idempotencyKey: 'key-1' };

    beforeEach(() => {
        vi.resetAllMocks();
    });

    it('returns the original campaign when the same key is repeated', async () => {
        (prisma.campaign.findUnique as Mock).mockResolvedValue(original);

        const response = await request(app)
            .post('/api/campaigns')
            .set('Authorization', `Bearer ${token}`)
            .set('Idempotency-Key', 'key-1')
            .send(body);

        expect(response.status).toBe(200);
        expect(response.body.id).toBe('camp-uuid');
        expect(prisma.campaign.create).not.toHaveBeenCalled();
    });

    it('creates a campaign with the key when none exists yet', async () => {
        (prisma.campaign.findUnique as Mock).mockResolvedValue(null);
        (prisma.campaign.create as Mock).mockResolvedValue({ ...original, idempotencyKey: 'key-2' });

        const response = await request(app)
            .post('/api/campaigns')
            .set('Authorization', `Bearer ${token}`)
            .set('Idempotency-Key', 'key-2')
            .send(body);

        expect(response.status).toBe(201);
        expect(prisma.campaign.create).toHaveBeenCalledWith(
            expect.objectContaining({ data: expect.objectContaining({ idempotencyKey: 'key-2' }) }),
        );
    });

    it('rejects an Idempotency-Key longer than 128 characters', async () => {
        const response = await request(app)
            .post('/api/campaigns')
            .set('Authorization', `Bearer ${token}`)
            .set('Idempotency-Key', 'x'.repeat(129))
            .send(body);

        expect(response.status).toBe(400);
        expect(prisma.campaign.create).not.toHaveBeenCalled();
    });
});
