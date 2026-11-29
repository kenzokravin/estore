declare global {
	namespace App {
		interface Locals {
			currency: string;
			/** Store paused and this visitor isn't an admin → hooks serve the holding page as 503. */
			paused?: boolean;
		}
		interface Error {
			message: string;
		}
	}
}
export {};
