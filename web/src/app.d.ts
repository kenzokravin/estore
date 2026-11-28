declare global {
	namespace App {
		interface Locals {
			currency: string;
		}
		interface Error {
			message: string;
		}
	}
}
export {};
